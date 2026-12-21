//! Structured conditions for mod stats. The importer keeps a stat's
//! condition (`On Kill`) and the text after it (`for 20s. Stacks up to 4x.`);
//! this turns both into data the calculator (and later the combat
//! simulator) can act on.

use serde::Serialize;
use wf_core::StatMod;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Condition {
    /// What turns the effect on: `On Kill`, `On Headshot`, `When Aiming`, ...
    pub trigger: Option<String>,
    pub duration: Option<f64>,
    pub max_stacks: Option<u32>,
    /// Multiplies by the number of different status effects on the target.
    pub per_status_type: bool,
    /// Scales with (combo multiplier − 1), like Blood Rush.
    pub combo_scaled: bool,
}

impl Condition {
    /// An effect that is always on (no trigger, no duration).
    pub fn is_always_on(&self) -> bool {
        self.trigger.is_none() && self.duration.is_none() && !self.combo_scaled
    }
}

/// Reads the condition of one stat line.
pub fn parse(stat: &StatMod) -> Condition {
    let mut c = Condition::default();
    let q = stat.qualifier.as_deref().unwrap_or("");
    let lower = q.to_ascii_lowercase();
    match stat.condition.as_deref() {
        // Squad stats come from auras: always on for whoever has them.
        Some("Squad") | None => {}
        Some(t) => c.trigger = Some(t.to_string()),
    }
    if lower.contains("combo multiplier") {
        c.combo_scaled = true;
    }
    if lower.contains("per status type") {
        c.per_status_type = true;
    }
    if c.trigger.is_none() && (lower.starts_with("when aiming") || lower.contains(" when aiming")) {
        c.trigger = Some("When Aiming".into());
    }
    if let Some(d) = number_after(&lower, "for ", "s") {
        c.duration = Some(d);
    }
    if let Some(n) = number_after(&lower, "stacks up to ", "x") {
        c.max_stacks = Some(n as u32);
    }
    // A duration alone means the effect is triggered by something the text
    // names elsewhere; keep it conditional.
    if c.trigger.is_none() && c.duration.is_some() {
        c.trigger = Some("Timed".into());
    }
    c
}

/// Finds `<prefix><number><suffix>` and returns the number.
fn number_after(text: &str, prefix: &str, suffix: &str) -> Option<f64> {
    let mut rest = text;
    while let Some(i) = rest.find(prefix) {
        let after = &rest[i + prefix.len()..];
        let num: String = after.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        if !num.is_empty() && after[num.len()..].starts_with(suffix) {
            return num.trim_end_matches('.').parse().ok();
        }
        rest = after;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use wf_core::modtext::parse_rank;

    fn cond(lines: &[&str]) -> Vec<Condition> {
        parse_rank(&lines.iter().map(|s| s.to_string()).collect::<Vec<_>>()).iter().map(parse).collect()
    }

    #[test]
    fn galvanized_hell() {
        let c = cond(&["+110% Multishot", "On Kill:\r\n+30% Multishot for 20s. Stacks up to 4x."]);
        assert!(c[0].is_always_on());
        assert_eq!(c[1].trigger.as_deref(), Some("On Kill"));
        assert_eq!(c[1].duration, Some(20.0));
        assert_eq!(c[1].max_stacks, Some(4));
    }

    #[test]
    fn galvanized_shot_per_status_type() {
        let c = cond(&["On Kill:\n+40% Direct Damage per Status Type affecting the target for 14s. Stacks up to 3x."]);
        assert!(c[0].per_status_type);
        assert_eq!(c[0].max_stacks, Some(3));
        assert_eq!(c[0].duration, Some(14.0));
    }

    #[test]
    fn blood_rush_and_argon_scope() {
        assert!(cond(&["+40% Critical Chance stacks with Combo Multiplier"])[0].combo_scaled);
        let c = cond(&["On Weak Point Hit:\n+135% Critical Chance when Aiming for 9s"]);
        assert_eq!(c[0].trigger.as_deref(), Some("On Weak Point Hit"));
        assert_eq!(c[0].duration, Some(9.0));
    }
}
