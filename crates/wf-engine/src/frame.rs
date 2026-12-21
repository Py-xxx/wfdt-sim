//! A Warframe in a build: its mods, arcanes, shards and Helminth swap, and
//! the ability stats they add up to.
//!
//! ```json
//! "frame": { "warframe": "Mesa",
//!            "mods": ["Umbral Intensify", "Intensify", "Primed Flow", "Streamline"],
//!            "shards": ["+10% Ability Strength"],
//!            "helminth": {"replaces": "Shatter Shield", "ability": "Roar"},
//!            "casts": ["Roar", "Shooting Gallery", {"ability": "Peacemaker", "mode": "channel"}] }
//! ```

use crate::build::BuildMod;
use crate::calc::ResolvedMod;
use crate::rules::RulesUsed;
use serde::{Deserialize, Serialize};
use wf_core::modtext::parse_rank;
use wf_core::{Ability, Mod, Stat, Warframe};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FrameBuild {
    pub warframe: String,
    #[serde(default)]
    pub mods: Vec<BuildMod>,
    /// Warframe arcanes. Only their constant stats count here; triggered
    /// effects need the simulator.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arcanes: Vec<BuildMod>,
    /// Archon shards and other flat bonuses, in the game's wording
    /// ("+10% Ability Strength"). Read by the mod text parser.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shards: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub helminth: Option<HelminthSwap>,
    /// Abilities the player casts in the fight, in priority order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub casts: Vec<CastPlan>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HelminthSwap {
    /// The frame's own ability the subsumed one takes the place of.
    pub replaces: String,
    pub ability: String,
}

/// `"Roar"` or `{"ability": "Peacemaker", "mode": "channel"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "CastPlanIn")]
pub struct CastPlan {
    pub ability: String,
    pub mode: CastMode,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CastPlanIn {
    Name(String),
    Full {
        ability: String,
        #[serde(default)]
        mode: Option<CastMode>,
    },
}

impl From<CastPlanIn> for CastPlan {
    fn from(c: CastPlanIn) -> Self {
        match c {
            CastPlanIn::Name(ability) => CastPlan { ability, mode: CastMode::default() },
            CastPlanIn::Full { ability, mode } => CastPlan { ability, mode: mode.unwrap_or_default() },
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastMode {
    /// Cast at the start and again whenever the effect runs out.
    #[default]
    KeepUp,
    /// Cast once at the start.
    Once,
    /// Toggle on and keep it on while energy lasts (Peacemaker, Razorwing).
    Channel,
}

/// Ability stats and pools after mods, as the arsenal shows them (1.0 =
/// 100%).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FrameStats {
    pub strength: f64,
    pub duration: f64,
    pub range: f64,
    pub efficiency: f64,
    pub casting_speed: f64,
    pub energy_max: f64,
    pub health: f64,
    pub shield: f64,
    pub armor: f64,
    /// Where each bonus came from: (source, stat, value).
    pub sources: Vec<(String, String, f64)>,
}

impl FrameStats {
    /// Energy an ability costs to cast (Ability Efficiency page: between
    /// 25% and 175% of the base cost).
    pub fn cost(&self, base: f64) -> f64 {
        base * (2.0 - self.efficiency).clamp(0.25, 1.75)
    }

    /// Energy per second a channelled ability drains (Ability Efficiency
    /// page: base × max((2 − efficiency) / duration, 25%)).
    pub fn drain(&self, base: f64) -> f64 {
        base * ((2.0 - self.efficiency) / self.duration.max(1e-9)).max(0.25)
    }
}

/// One of the frame's four slots after a Helminth swap.
#[derive(Debug, Clone, Serialize)]
pub struct SlotAbility {
    pub ability: Ability,
    /// Subsumed through the Helminth (uses the Helminth values).
    pub helminth: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedFrame {
    pub warframe: Warframe,
    pub abilities: Vec<SlotAbility>,
    pub stats: FrameStats,
    pub casts: Vec<CastPlan>,
    /// What each planned cast does, in `casts` order.
    pub outcomes: Vec<CastOutcome>,
    pub notes: Vec<String>,
}

impl ResolvedFrame {
    pub fn slot(&self, name: &str) -> Option<&SlotAbility> {
        self.abilities.iter().find(|s| s.ability.name.eq_ignore_ascii_case(name))
    }
}

/// Umbral Set (wiki, Umbral Set@2813624): with 2 or 3 equipped, Intensify
/// gains 25% / 75%, Vitality and Fiber 30% / 80%.
pub fn umbral_bonus(mod_name: &str, equipped: usize) -> f64 {
    let intensify = mod_name.eq_ignore_ascii_case("Umbral Intensify");
    match (equipped, intensify) {
        (0 | 1, _) => 1.0,
        (2, true) => 1.25,
        (2, false) => 1.3,
        (_, true) => 1.75,
        (_, false) => 1.8,
    }
}

/// Health, shield and energy a Warframe gains by rank 30 (wiki, Warframes:
/// +100 Health, +100 Shields, +50 Energy; frames with other rank-up
/// bonuses are listed there as exceptions).
pub const RANK30_HEALTH: f64 = 100.0;
pub const RANK30_SHIELD: f64 = 100.0;
pub const RANK30_ENERGY: f64 = 50.0;

/// What casting an ability does, as its script says: costs after the
/// frame's stats, and the buffs it gives.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CastOutcome {
    pub ability: String,
    pub helminth: bool,
    /// Energy to cast, after Efficiency.
    pub cost: f64,
    /// Energy per second while on, after Efficiency and Duration
    /// (channelled abilities).
    pub drain: Option<f64>,
    /// Seconds the player cannot fire, after Casting Speed.
    pub cast_time: f64,
    pub effects: Vec<TimedBuff>,
    /// Recasting while active refreshes it; otherwise it cannot be recast
    /// until it ends.
    pub refreshable: bool,
    /// The Exalted weapon a channelled ability gives.
    pub exalted_weapon: Option<String>,
    /// Multiplies energy income while active (Nourish).
    pub energy_multiplier: Option<(f64, f64)>,
    pub rules: Vec<&'static str>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TimedBuff {
    pub buff: crate::build::Buff,
    /// Seconds; infinite while a channelled ability is on.
    pub duration: f64,
}

impl CastOutcome {
    /// How long the cast's effects last (the longest buff).
    pub fn lasts(&self) -> f64 {
        if self.drain.is_some() {
            return f64::INFINITY;
        }
        self.effects.iter().map(|e| e.duration).fold(0.0, f64::max)
    }
}

pub fn resolve_frame(
    cat: &dyn crate::resolve::Catalog,
    fb: &FrameBuild,
    rules: &mut RulesUsed,
) -> Result<ResolvedFrame, String> {
    let mut notes = Vec::new();
    let mut frames = cat.warframes(&fb.warframe);
    if frames.is_empty() {
        return Err(format!("no Warframe named {:?}", fb.warframe));
    }
    let warframe = frames.remove(0);

    // Abilities: the frame's four, one replaced through the Helminth.
    let mut abilities = Vec::new();
    for r in &warframe.abilities {
        let replaced = fb.helminth.as_ref().is_some_and(|h| h.replaces.eq_ignore_ascii_case(&r.name));
        let (name, helminth) = match (&fb.helminth, replaced) {
            (Some(h), true) => (h.ability.clone(), true),
            _ => (r.name.clone(), false),
        };
        let ability = cat
            .ability(&name)
            .ok_or_else(|| format!("no ability data for {name:?} (run `wfsim sync` to import ability numbers)"))?;
        if helminth && !ability.subsumable {
            return Err(format!("{name} is not a Helminth ability"));
        }
        abilities.push(SlotAbility { ability, helminth });
    }
    if let Some(h) = &fb.helminth {
        if !abilities.iter().any(|s| s.helminth) {
            return Err(format!("{} has no ability named {:?} to replace", warframe.name, h.replaces));
        }
        rules.add("frame.helminth_values");
    }
    for c in &fb.casts {
        if !abilities.iter().any(|s| s.ability.name.eq_ignore_ascii_case(&c.ability)) {
            return Err(format!("{} has no ability {:?} to cast", warframe.name, c.ability));
        }
    }

    // Stat lines: mods (with set bonuses), arcanes, shards.
    let mut lines: Vec<(String, ResolvedMod, f64)> = Vec::new();
    let resolve_named = |name: &str, rank: Option<u32>, arcane: bool| -> Result<(ResolvedMod, Mod), String> {
        let mut found: Vec<Mod> = cat
            .mods(name)
            .into_iter()
            .filter(|m| {
                if arcane {
                    m.arcane.as_deref().is_some_and(|a| a.eq_ignore_ascii_case("warframe"))
                } else {
                    m.arcane.is_none()
                        && (matches!(m.mod_type.as_deref(), Some("WARFRAME" | "AURA"))
                            || m.compat_name.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(&warframe.name)))
                }
            })
            .collect();
        // The regular mod over Flawed, Beginner, Kahl and unreleased
        // ("Expert", no description) variants.
        found.sort_by_key(|m| {
            let id = m.id.as_str();
            (
                m.is_flawed || id.contains("Beginner") || id.contains("Kahl"),
                id.contains("Expert") || m.description.is_none(),
            )
        });
        let m = found
            .into_iter()
            .next()
            .ok_or_else(|| format!("no Warframe {} named {name:?}", if arcane { "arcane" } else { "mod" }))?;
        let max = m.ranks.len().saturating_sub(1) as u32;
        let r = rank.unwrap_or(max).min(max);
        let raw = m.ranks.get(r as usize).map(|x| x.raw.clone()).unwrap_or_default();
        Ok((ResolvedMod { name: m.name.clone(), rank: Some(r), stats: parse_rank(&raw) }, m))
    };
    let mut set_ids: Vec<Option<String>> = Vec::new();
    for bm in &fb.mods {
        match bm {
            BuildMod::Named { name, rank } => {
                let (rm, m) = resolve_named(name, *rank, false)?;
                set_ids.push(m.set.as_ref().map(|s| s.id.to_string()));
                lines.push((rm.name.clone(), rm, 1.0));
            }
            BuildMod::Custom { custom } => {
                set_ids.push(None);
                lines.push((
                    custom.name.clone(),
                    ResolvedMod { name: custom.name.clone(), rank: None, stats: parse_rank(&custom.lines) },
                    1.0,
                ));
            }
        }
    }
    if fb.mods.len() > 10 {
        return Err(format!("a Warframe takes 10 mods (8, aura, exilus); the build lists {}", fb.mods.len()));
    }
    // Umbral set bonus.
    for i in 0..lines.len() {
        if let Some(id) = &set_ids[i] {
            if id.contains("/Umbra/") {
                let n = set_ids.iter().filter(|s| s.as_deref() == Some(id.as_str())).count();
                lines[i].2 = umbral_bonus(&lines[i].0, n);
                if n > 1 {
                    rules.add("frame.umbral_set");
                }
            }
        }
    }
    if fb.arcanes.len() > 2 {
        return Err(format!("a Warframe takes two arcanes; the build lists {}", fb.arcanes.len()));
    }
    for a in &fb.arcanes {
        match a {
            BuildMod::Named { name, rank } => {
                let (rm, _) = resolve_named(name, *rank, true)?;
                lines.push((rm.name.clone(), rm, 1.0));
            }
            BuildMod::Custom { custom } => {
                lines.push((
                    custom.name.clone(),
                    ResolvedMod { name: custom.name.clone(), rank: None, stats: parse_rank(&custom.lines) },
                    1.0,
                ));
            }
        }
    }
    if !fb.shards.is_empty() {
        lines.push((
            "Shards".into(),
            ResolvedMod { name: "Shards".into(), rank: None, stats: parse_rank(&fb.shards) },
            1.0,
        ));
    }

    let (mut strength, mut duration, mut range, mut efficiency, mut casting) = (1.0, 1.0, 1.0, 1.0, 0.0);
    let (mut energy_b, mut health_b, mut shield_b, mut armor_b) = (0.0, 0.0, 0.0, 0.0);
    let mut sources = Vec::new();
    for (name, rm, mult) in &lines {
        if rm.stats.is_empty() {
            notes.push(format!("{name}: no stat the engine reads"));
        }
        for s in &rm.stats {
            if s.condition.is_some() {
                notes.push(format!("{name}: conditional \"{}\" not counted in frame stats", s.raw));
                continue;
            }
            let v = s.value * mult;
            let slot = match &s.stat {
                Stat::AbilityStrength => &mut strength,
                Stat::AbilityDuration => &mut duration,
                Stat::AbilityRange => &mut range,
                Stat::AbilityEfficiency => &mut efficiency,
                Stat::CastingSpeed => &mut casting,
                Stat::Energy => &mut energy_b,
                Stat::Health => &mut health_b,
                Stat::Shield => &mut shield_b,
                Stat::Armor => &mut armor_b,
                Stat::Unparsed(t) => {
                    notes.push(format!("{name}: \"{t}\" not understood"));
                    continue;
                }
                _ => continue,
            };
            *slot += v;
            sources.push((name.clone(), format!("{:?}", s.stat).to_ascii_lowercase(), v));
        }
    }
    rules.add("frame.rank30_stats");
    let base = |x: f64| x;
    let energy0 = base(warframe.energy.value) + RANK30_ENERGY;
    let health0 = warframe.health.value + RANK30_HEALTH;
    let shield0 = warframe.shield.value + RANK30_SHIELD;
    let stats = FrameStats {
        strength,
        duration,
        range,
        efficiency,
        casting_speed: casting,
        energy_max: energy0 * (1.0 + energy_b),
        health: health0 * (1.0 + health_b),
        shield: shield0 * (1.0 + shield_b),
        armor: warframe.armor.value * (1.0 + armor_b),
        sources,
    };
    rules.add("frame.cost_drain");
    let mut rf = ResolvedFrame { warframe, abilities, stats, casts: fb.casts.clone(), outcomes: Vec::new(), notes };
    for c in &fb.casts {
        let slot = rf.slot(&c.ability).cloned().expect("checked above");
        let o = cat.cast(&slot, &rf.stats)?;
        if c.mode == CastMode::Channel && o.drain.is_none() {
            return Err(format!("{} is not a channelled ability; cast it with mode keep_up or once", o.ability));
        }
        for r in &o.rules {
            rules.add(r);
        }
        rf.notes.extend(o.notes.iter().map(|n| format!("{}: {n}", o.ability)));
        rf.outcomes.push(o);
    }
    Ok(rf)
}

/// The build with the frame applied: Ability Strength from the frame's
/// mods (unless the build sets it) and the buffs of the casts `active`
/// says are on.
pub fn with_frame(
    build: &crate::build::Build,
    rf: &ResolvedFrame,
    active: impl Fn(usize) -> bool,
) -> crate::build::Build {
    let mut b = build.clone();
    if b.ability_strength.is_none() {
        b.ability_strength = Some(rf.stats.strength);
    }
    for (i, o) in rf.outcomes.iter().enumerate() {
        if active(i) {
            b.buffs.extend(o.effects.iter().map(|e| e.buff.clone()));
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(eff: f64, dur: f64) -> FrameStats {
        FrameStats {
            strength: 1.0,
            duration: dur,
            range: 1.0,
            efficiency: eff,
            casting_speed: 0.0,
            energy_max: 150.0,
            health: 0.0,
            shield: 0.0,
            armor: 0.0,
            sources: vec![],
        }
    }

    #[test]
    fn cost_and_drain_follow_the_efficiency_page() {
        // Cost floor: 25% of base.
        assert_eq!(stats(1.9, 1.0).cost(100.0), 25.0);
        assert_eq!(stats(1.3, 1.0).cost(100.0), 70.0);
        assert_eq!(stats(-0.5, 1.0).cost(100.0), 175.0);
        // Peacemaker, 15/s: 130% efficiency, 150% duration -> 15 × 0.7/1.5 = 7.
        assert!((stats(1.3, 1.5).drain(15.0) - 7.0).abs() < 1e-9);
        // Drain floor: 25%.
        assert_eq!(stats(1.75, 1.0).drain(16.0), 4.0);
    }

    #[test]
    fn umbral_set_scales() {
        assert_eq!(umbral_bonus("Umbral Intensify", 3), 1.75);
        assert_eq!(umbral_bonus("Umbral Fiber", 2), 1.3);
        assert_eq!(umbral_bonus("Umbral Intensify", 1), 1.0);
    }
}
