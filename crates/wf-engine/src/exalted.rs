//! How an Exalted weapon's ability scales it. The wiki states this per
//! ability, and the abilities disagree: Razorwing multiplies the Dex
//! Pixia's base damage by Ability Strength, while Peacemaker gives the
//! Regulators a fixed base and puts Strength into the damage-mod pool, with
//! its own damage and fire-rate ramps. Weapons not listed here fall back to
//! the generic (assumed) base multiplier.

use wf_core::Weapon;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StrengthScaling {
    /// Base damage × Ability Strength (`exalted.razorwing`, or the generic
    /// `damage.ability_strength` assumption).
    BaseMultiplier { rule: &'static str },
    /// Peacemaker (`exalted.peacemaker`).
    Peacemaker,
}

/// Peacemaker's damage-pool bonus per 100% Ability Strength (rank 3).
pub const PEACEMAKER_STRENGTH_POOL: f64 = 1.5;
/// Ramp bonus per burst, and bursts to reach the cap (+150%).
pub const PEACEMAKER_RAMP_PER_BURST: f64 = 0.075;
pub const PEACEMAKER_RAMP_BURSTS: u32 = 20;
/// Shots per burst.
pub const PEACEMAKER_BURST_SHOTS: u32 = 2;
/// Fire rate ramps from this share of full to full over `..._SECONDS` of
/// firing, and resets after `..._RESET` seconds without a shot.
pub const PEACEMAKER_FIRE_RATE_START: f64 = 0.25;
pub const PEACEMAKER_FIRE_RATE_SECONDS: f64 = 3.5;
pub const PEACEMAKER_FIRE_RATE_RESET: f64 = 2.0;

pub fn scaling(weapon: &Weapon) -> StrengthScaling {
    let n = weapon.name.to_ascii_lowercase();
    if n == "regulators" || n == "regulators prime" {
        StrengthScaling::Peacemaker
    } else if n == "dex pixia" || n == "dex pixia prime" {
        StrengthScaling::BaseMultiplier { rule: "exalted.razorwing" }
    } else {
        StrengthScaling::BaseMultiplier { rule: "damage.ability_strength" }
    }
}

/// Peacemaker's damage ramp after `bursts` bursts: the first burst already
/// has +7.5%, the 20th and later +150%.
pub fn peacemaker_ramp(bursts: u32) -> f64 {
    1.0 + PEACEMAKER_RAMP_PER_BURST * f64::from(bursts.clamp(1, PEACEMAKER_RAMP_BURSTS))
}

/// Share of full fire rate after `firing` seconds of continuous fire.
pub fn peacemaker_fire_rate_share(firing: f64) -> f64 {
    let f = (firing / PEACEMAKER_FIRE_RATE_SECONDS).clamp(0.0, 1.0);
    PEACEMAKER_FIRE_RATE_START + (1.0 - PEACEMAKER_FIRE_RATE_START) * f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramps() {
        assert_eq!(peacemaker_ramp(1), 1.075);
        assert!((peacemaker_ramp(8) - 1.6).abs() < 1e-12, "wiki: 1 + 150% × 8/20");
        assert_eq!(peacemaker_ramp(20), 2.5);
        assert_eq!(peacemaker_ramp(50), 2.5);
        assert_eq!(peacemaker_fire_rate_share(0.0), 0.25);
        assert_eq!(peacemaker_fire_rate_share(3.5), 1.0);
    }
}
