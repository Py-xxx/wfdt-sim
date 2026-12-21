//! Number handling shared by importer and tests.

/// The Public Export stores 32-bit floats, so values arrive as
/// `0.060000002` or `2.9999995`. Rounding to 6 significant digits removes
/// that noise while keeping every real digit the game uses.
pub fn clean_f32_noise(v: f64) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let digits = 6 - (v.abs().log10().floor() as i32) - 1;
    let factor = 10f64.powi(digits);
    let r = (v * factor).round() / factor;
    // Trim representation error introduced by the division.
    format!("{r:.*}", digits.max(0) as usize).parse().unwrap_or(r)
}

/// True when two numbers from different sources should count as the same
/// value: the wiki rounds (5.83 vs 5.8333335), so allow 0.5% relative or
/// 0.005 absolute difference.
pub fn approx_eq(a: f64, b: f64) -> bool {
    let diff = (a - b).abs();
    diff <= 0.005 || diff <= 0.005 * a.abs().max(b.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_float32_noise() {
        assert_eq!(clean_f32_noise(0.060000002), 0.06);
        assert_eq!(clean_f32_noise(2.9999995), 3.0);
        assert_eq!(clean_f32_noise(49.999954), 50.0);
        assert_eq!(clean_f32_noise(999.99994), 1000.0);
        assert_eq!(clean_f32_noise(7.9200001), 7.92);
        assert_eq!(clean_f32_noise(8.75), 8.75);
        assert_eq!(clean_f32_noise(0.1371429), 0.137143);
    }

    #[test]
    fn approx_matches_wiki_rounding() {
        assert!(approx_eq(5.83, 5.8333335));
        assert!(approx_eq(28.6, 28.571428));
        assert!(!approx_eq(50.0, 160.0));
    }
}
