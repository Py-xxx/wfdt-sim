//! Scenarios (who you fight, where, for how long) and player realism.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScenarioKind {
    /// Time to kill the listed units; ends when all are dead.
    #[default]
    SingleTarget,
    /// A wave (or waves) walking at you; measures clear time and kill rate.
    Room,
    /// One unkillable target with the first unit's defenses; measures
    /// burst and sustained DPS over the duration.
    Dummy,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spawn {
    /// Enemy name as the wiki has it (`Heavy Gunner`).
    pub unit: String,
    #[serde(default = "one")]
    pub count: u32,
    #[serde(default)]
    pub eximus: bool,
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scenario {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub kind: ScenarioKind,
    /// Enemy level (Steel Path's +100 included).
    pub level: f64,
    #[serde(default)]
    pub steel_path: bool,
    pub enemies: Vec<Spawn>,
    /// Metres from the player where enemies appear.
    #[serde(default = "default_distance")]
    pub distance: f64,
    /// Metres enemies are spread around their spawn point.
    #[serde(default = "default_spread")]
    pub spread: f64,
    /// Seconds before the fight stops.
    #[serde(default = "default_duration")]
    pub duration: f64,
    /// Seconds between waves; the whole list spawns again each wave.
    #[serde(default)]
    pub wave_interval: Option<f64>,
    #[serde(default)]
    pub waves: Option<u32>,
    /// Whether enemies walk towards the player.
    #[serde(default = "yes")]
    pub moving: bool,
    /// Whether enemies attack the player. Default: when the build has a
    /// Warframe (its health, shields and armor are needed).
    #[serde(default)]
    pub enemies_attack: Option<bool>,
    /// Whether enemies drop health and energy orbs (`orb.drops`). Off for
    /// the Simulacrum, which has none (`realism.no_orbs_simulacrum`).
    #[serde(default = "yes")]
    pub orbs: bool,
}

fn default_distance() -> f64 {
    15.0
}
fn default_spread() -> f64 {
    4.0
}
fn default_duration() -> f64 {
    60.0
}
fn yes() -> bool {
    true
}

impl Scenario {
    pub fn single(unit: &str, level: f64) -> Scenario {
        Scenario {
            name: None,
            kind: ScenarioKind::SingleTarget,
            level,
            steel_path: false,
            enemies: vec![Spawn { unit: unit.into(), count: 1, eximus: false }],
            distance: default_distance(),
            spread: 0.0,
            duration: default_duration(),
            wave_interval: None,
            waves: None,
            moving: false,
            enemies_attack: None,
            orbs: true,
        }
    }

    pub fn dummy(unit: &str, level: f64, duration: f64) -> Scenario {
        Scenario { kind: ScenarioKind::Dummy, duration, ..Scenario::single(unit, level) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    Casual,
    #[default]
    Good,
    Perfect,
}

/// How the player plays (`realism.*` rules). Presets are estimates until
/// calibrated; every field can be set on its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Realism {
    /// Share of shots that hit at up to 15 m.
    pub accuracy: f64,
    /// Share of hits on the head when the unit has one.
    pub headshot_rate: f64,
    /// Seconds between a kill and the first shot at the next target.
    pub retarget_delay: f64,
    /// Share of time spent not shooting (moving, picking up, reviving).
    pub downtime: f64,
    /// Highest rate a semi-auto trigger is pulled, shots per second.
    pub max_semi_rate: f64,
    /// Reload by hand before the magazine runs dry (skips the reload delay).
    pub manual_reload: bool,
    /// Chance a kill leaves an ammo pickup the player collects.
    pub ammo_pickup_chance: f64,
    /// Aiming down sights while firing (for `When Aiming` effects).
    pub aiming: bool,
    /// Warframe energy per second from outside the fight's own orbs
    /// (Zenurik, allies' Energize; `realism.energy_income`): off by default;
    /// 1000 never runs short. Orbs from kills are simulated on their own
    /// (`orb.drops`), and mods such as Energy Siphon regenerate on top
    /// (`frame.energy_regen`).
    #[serde(default = "default_energy")]
    pub energy_per_s: f64,
    /// Share of shots at a crystallized enemy that hit its growth
    /// (`realism.growth_hits`).
    #[serde(default = "default_growth")]
    pub growth_hit_rate: f64,
    /// With the enemy AI: a scale on its hit chance (1 = the model as is,
    /// `realism.ai_modifiers`). Without it: share of enemy shots and swings
    /// that hit the player (`realism.incoming_hits`).
    #[serde(default = "default_incoming")]
    pub incoming_hit_rate: f64,
    /// With the enemy AI: chance each burst goes ahead (1 = always,
    /// `realism.ai_modifiers`). Without it: share of the time each enemy is
    /// shooting at the player (`enemy.fire_share`).
    #[serde(default = "default_fire_share")]
    pub enemy_fire_share: f64,
    /// Enemies fire, move and take cover as the AI model says
    /// (`enemy.burst_fire`, `enemy.aim_graph`, `enemy.ai_movement`). Off:
    /// steady fire at the weapon's rate, for checking defences.
    #[serde(default = "yes")]
    pub enemy_ai: bool,
    /// Share of the time the player sprints, slides, jumps or wall-runs,
    /// which spoils enemy aim (`enemy.player_movement`).
    #[serde(default = "default_movement")]
    pub player_movement: f64,
    /// Width in degrees of the arc in front of the player a melee swing
    /// sweeps (`melee.sweep_arc`); 360 hits all around.
    #[serde(default = "default_melee_arc")]
    pub melee_arc: f64,
    /// Share of dropped orbs the player picks up (`realism.orb_pickup`).
    #[serde(default = "default_orb_pickup")]
    pub orb_pickup: f64,
    /// Seconds from a kill to picking up its orbs (`realism.orb_pickup`).
    #[serde(default = "default_orb_delay")]
    pub orb_delay: f64,
}

fn default_orb_pickup() -> f64 {
    0.7
}

fn default_orb_delay() -> f64 {
    3.0
}

fn default_melee_arc() -> f64 {
    180.0
}

fn default_incoming() -> f64 {
    1.0
}

fn default_fire_share() -> f64 {
    1.0
}

fn default_movement() -> f64 {
    0.4
}

fn default_growth() -> f64 {
    0.8
}

fn default_energy() -> f64 {
    0.0
}

impl Realism {
    pub fn preset(p: Preset) -> Realism {
        match p {
            Preset::Casual => Realism {
                accuracy: 0.6,
                headshot_rate: 0.1,
                retarget_delay: 0.6,
                downtime: 0.25,
                max_semi_rate: 5.0,
                manual_reload: false,
                ammo_pickup_chance: 0.3,
                aiming: false,
                energy_per_s: 0.0,
                growth_hit_rate: 0.5,
                incoming_hit_rate: 1.0,
                enemy_fire_share: 1.0,
                enemy_ai: true,
                player_movement: 0.2,
                melee_arc: 180.0,
                orb_pickup: 0.5,
                orb_delay: 5.0,
            },
            Preset::Good => Realism {
                accuracy: 0.8,
                headshot_rate: 0.35,
                retarget_delay: 0.3,
                downtime: 0.1,
                max_semi_rate: 8.0,
                manual_reload: false,
                ammo_pickup_chance: 0.4,
                aiming: true,
                energy_per_s: 0.0,
                growth_hit_rate: 0.8,
                incoming_hit_rate: 1.0,
                enemy_fire_share: 1.0,
                enemy_ai: true,
                player_movement: 0.4,
                melee_arc: 180.0,
                orb_pickup: 0.7,
                orb_delay: 3.0,
            },
            Preset::Perfect => Realism {
                accuracy: 1.0,
                headshot_rate: 1.0,
                retarget_delay: 0.0,
                downtime: 0.0,
                max_semi_rate: 20.0,
                manual_reload: true,
                ammo_pickup_chance: 0.5,
                aiming: true,
                energy_per_s: 1000.0,
                growth_hit_rate: 1.0,
                incoming_hit_rate: 1.0,
                enemy_fire_share: 1.0,
                enemy_ai: true,
                player_movement: 0.6,
                melee_arc: 180.0,
                orb_pickup: 1.0,
                orb_delay: 1.5,
            },
        }
    }

    /// Hit chance at a distance (`realism.accuracy_range`).
    pub fn hit_chance(&self, distance: f64) -> f64 {
        if distance <= 15.0 {
            self.accuracy
        } else {
            self.accuracy * 15.0 / distance
        }
    }
}

impl Default for Realism {
    fn default() -> Self {
        Realism::preset(Preset::Good)
    }
}

/// Realism as given in JSON: a preset name, optionally with overrides.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RealismInput {
    #[serde(default)]
    pub preset: Preset,
    #[serde(flatten)]
    pub overrides: serde_json::Map<String, serde_json::Value>,
}

impl RealismInput {
    pub fn resolve(&self) -> Result<Realism, String> {
        let mut v = serde_json::to_value(Realism::preset(self.preset)).expect("serializable");
        for (k, x) in &self.overrides {
            if v.get(k).is_none() {
                return Err(format!("unknown realism setting {k:?}"));
            }
            v[k] = x.clone();
        }
        serde_json::from_value(v).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenario_json_defaults() {
        let s: Scenario = serde_json::from_str(r#"{"level": 100, "enemies": [{"unit": "Heavy Gunner"}]}"#).unwrap();
        assert_eq!(s.kind, ScenarioKind::SingleTarget);
        assert_eq!((s.distance, s.duration, s.enemies[0].count), (15.0, 60.0, 1));
    }

    #[test]
    fn realism_overrides() {
        let r: RealismInput = serde_json::from_str(r#"{"preset": "casual", "headshot_rate": 0.5}"#).unwrap();
        let r = r.resolve().unwrap();
        assert_eq!((r.accuracy, r.headshot_rate), (0.6, 0.5));
        let bad: RealismInput = serde_json::from_str(r#"{"aim": 1}"#).unwrap();
        assert!(bad.resolve().is_err());
        assert_eq!(Realism::preset(Preset::Good).hit_chance(30.0), 0.4);
    }
}
