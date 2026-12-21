//! The game's rounding steps.

/// Rounds a damage type value to the nearest 1/32 of the attack's modded
/// base damage (`quantization.types`).
pub fn damage_type(value: f64, modded_base: f64) -> f64 {
    if modded_base <= 0.0 || value == 0.0 {
        return value;
    }
    let x = value / modded_base;
    x.signum() * ((x.abs() * 32.0 + 0.5).floor() / 32.0) * modded_base
}

/// Rounds a base critical multiplier to the game's 12-bit step, computed in
/// binary32 (`crit.base_quantization`).
pub fn crit_multiplier(base: f64) -> f64 {
    let x = (base as f32).clamp(0.0, 32.0);
    let code = (x * (4095.0f32 / 32.0) + 0.5).floor();
    f64::from(code * (32.0f32 / 4095.0))
}

/// What a damage pop-up and the health bar show (`damage.popup_rounding`).
pub fn popup(raw: f64) -> f64 {
    (raw + 0.5).floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wiki_quantization_example() {
        // Damage/Calculation: 30/30/40 of 100 -> 31.25 / 31.25 / 40.625.
        assert_eq!(damage_type(30.0, 100.0), 31.25);
        assert_eq!(damage_type(40.0, 100.0), 40.625);
        // Maim: 40 Slash × 2.2 -> 87.5.
        assert_eq!(damage_type(40.0 * 2.2, 100.0), 87.5);
        assert_eq!(damage_type(-30.0, 100.0), -31.25);
    }

    #[test]
    fn crit_multiplier_steps() {
        // 32/4095 steps: 2.0 itself lands on 256 × 32/4095 = 2.000488.
        assert!((crit_multiplier(2.0) - 2.000_488).abs() < 1e-6);
        assert!((crit_multiplier(2.3) - 2.297_436).abs() < 1e-5);
        assert!((crit_multiplier(1.5) - 1.500_366).abs() < 1e-5);
    }
}
