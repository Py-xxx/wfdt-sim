//! Judging observations against a plan's hypotheses.

use crate::plan::{Plan, Tol};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One thing seen in the Simulacrum, keyed like the plan's observables.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Observation {
    pub key: String,
    /// A number, a list (elements), or for a share either the share or a
    /// count with `samples`.
    pub value: Value,
    /// For shares: how many procs were counted in all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mismatch {
    pub key: String,
    pub observed: Value,
    pub predicted: Value,
    pub allowed: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub hypothesis: String,
    pub consistent: bool,
    pub matched: Vec<String>,
    pub mismatched: Vec<Mismatch>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Exactly one reading fits: the default.
    SupportsDefault,
    /// Exactly one reading fits: an alternative.
    SupportsAlternative,
    /// Several readings fit (or nothing tells them apart).
    Inconclusive,
    /// No reading fits.
    Contradicted,
    /// Build test: the prediction fits.
    Matches,
    /// Build test: the prediction does not fit.
    Differs,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Verdict {
    pub outcome: Outcome,
    /// The reading that fits, when exactly one does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hypothesis: Option<String>,
    pub checks: Vec<Check>,
    /// Observations with no prediction to compare.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unused: Vec<String>,
}

fn share_of(o: &Observation) -> Option<(f64, Option<u64>)> {
    let v = o.value.as_f64()?;
    match o.samples {
        Some(n) if n > 0 && v > 1.0 => Some((v / n as f64, Some(n))),
        n => Some((v, n)),
    }
}

/// Whether `o` agrees with `predicted` under `tol`; the second value says
/// what was allowed.
fn agrees(tol: Tol, o: &Observation, predicted: &Value) -> (bool, String) {
    match tol {
        Tol::Exact => {
            let ok = match (o.value.as_f64(), predicted.as_f64()) {
                (Some(a), Some(b)) => (a - b).abs() < 1e-9,
                _ => norm(&o.value) == norm(predicted),
            };
            (ok, "exact".into())
        }
        Tol::Popup => {
            let (Some(a), Some(b)) = (o.value.as_f64(), predicted.as_f64()) else { return (false, "a number".into()) };
            let tol = (b.abs() * 0.001).max(1.0);
            ((a - b).abs() <= tol, format!("± {tol:.0}"))
        }
        Tol::Absolute { value } => {
            let (Some(a), Some(b)) = (o.value.as_f64(), predicted.as_f64()) else { return (false, "a number".into()) };
            ((a - b).abs() <= value, format!("± {value}"))
        }
        Tol::Share => {
            let (Some((a, n)), Some(p)) = (share_of(o), predicted.as_f64()) else { return (false, "a share".into()) };
            let n = n.unwrap_or(0);
            if n == 0 {
                return (true, "no sample count given: any share fits".into());
            }
            let tol = 2.5 * (p * (1.0 - p) / n as f64).sqrt() + 0.5 / n as f64;
            ((a - p).abs() <= tol, format!("± {tol:.3} (2.5σ, {n} procs)"))
        }
        Tol::Range => {
            let Some(a) = o.value.as_f64() else { return (false, "seconds".into()) };
            let lo = predicted.get(0).and_then(Value::as_f64).unwrap_or(0.0);
            let hi = predicted.get(2).and_then(Value::as_f64).unwrap_or(f64::INFINITY);
            let (lo, hi) = ((lo - 0.3).max(0.0), hi + 0.3);
            (a >= lo && a <= hi, format!("{lo:.2}–{hi:.2} s"))
        }
        Tol::Spread => {
            let Some(a) = o.value.as_f64() else { return (false, "a number".into()) };
            let at = |i: usize| predicted.get(i).and_then(Value::as_f64);
            let (Some(lo), Some(mid), Some(hi)) = (at(0), at(1), at(2)) else {
                return (false, "a predicted range".into());
            };
            let margin = (0.1 * mid.abs()).max(if mid.abs() >= 1.0 { 0.5 } else { 0.02 });
            let (lo, hi) = ((lo - margin).max(0.0), hi + margin);
            (a >= lo && a <= hi, format!("{lo:.2}–{hi:.2}"))
        }
    }
}

fn norm(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(s.trim().to_lowercase()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        x => x.clone(),
    }
}

pub fn judge(plan: &Plan, observations: &[Observation]) -> Verdict {
    let mut unused = Vec::new();
    let mut checks: Vec<Check> = plan
        .hypotheses
        .iter()
        .map(|h| Check { hypothesis: h.name.clone(), consistent: true, matched: vec![], mismatched: vec![] })
        .collect();
    for o in observations {
        let Some(obs) = plan.observe.iter().find(|x| x.key == o.key) else {
            unused.push(o.key.clone());
            continue;
        };
        for (h, c) in plan.hypotheses.iter().zip(checks.iter_mut()) {
            let Some(p) = h.values.get(&o.key) else { continue };
            let (ok, allowed) = agrees(obs.tolerance, o, p);
            if ok {
                c.matched.push(o.key.clone());
            } else {
                c.consistent = false;
                c.mismatched.push(Mismatch {
                    key: o.key.clone(),
                    observed: o.value.clone(),
                    predicted: p.clone(),
                    allowed,
                });
            }
        }
    }
    let compared = checks.first().is_some_and(|c| !c.matched.is_empty() || !c.mismatched.is_empty());
    let fitting: Vec<&Check> = checks.iter().filter(|c| c.consistent).collect();
    let (outcome, hypothesis) = if plan.kind == "build" {
        if checks.iter().all(|c| c.consistent) && compared {
            (Outcome::Matches, Some("predicted".to_string()))
        } else if !compared {
            (Outcome::Inconclusive, None)
        } else {
            (Outcome::Differs, None)
        }
    } else if !compared {
        (Outcome::Inconclusive, None)
    } else {
        match fitting.as_slice() {
            [] => (Outcome::Contradicted, None),
            [one] if one.hypothesis == "default" => (Outcome::SupportsDefault, Some(one.hypothesis.clone())),
            [one] => (Outcome::SupportsAlternative, Some(one.hypothesis.clone())),
            _ => (Outcome::Inconclusive, None),
        }
    };
    Verdict { outcome, hypothesis, checks, unused }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Hypothesis, Observable};
    use serde_json::json;

    fn plan() -> Plan {
        let h = |name: &str, ticks: u32, tick: f64| Hypothesis {
            name: name.into(),
            statement: String::new(),
            values: [("dot.Slash.ticks".to_string(), json!(ticks)), ("dot.Slash.tick".to_string(), json!(tick))].into(),
        };
        Plan {
            kind: "rule".into(),
            subject: "dot.first_tick".into(),
            rule_status: None,
            build: Default::default(),
            target: json!({}),
            scenario: None,
            steps: vec![],
            observe: vec![
                Observable { key: "dot.Slash.ticks".into(), what: String::new(), tolerance: Tol::Exact },
                Observable { key: "dot.Slash.tick".into(), what: String::new(), tolerance: Tol::Popup },
            ],
            hypotheses: vec![h("default", 6, 120.0), h("on_proc", 7, 120.0)],
            distinguishable: true,
            samples_needed: Default::default(),
            notes: vec![],
        }
    }

    fn obs(key: &str, v: Value) -> Observation {
        Observation { key: key.into(), value: v, samples: None, note: None }
    }

    #[test]
    fn picks_the_one_reading_that_fits() {
        let v = judge(&plan(), &[obs("dot.Slash.ticks", json!(7)), obs("dot.Slash.tick", json!(121))]);
        assert_eq!(v.outcome, Outcome::SupportsAlternative);
        assert_eq!(v.hypothesis.as_deref(), Some("on_proc"));
        let v = judge(&plan(), &[obs("dot.Slash.ticks", json!(6))]);
        assert_eq!(v.outcome, Outcome::SupportsDefault);
    }

    #[test]
    fn same_value_under_both_is_inconclusive_and_none_is_contradicted() {
        assert_eq!(judge(&plan(), &[obs("dot.Slash.tick", json!(120))]).outcome, Outcome::Inconclusive);
        assert_eq!(judge(&plan(), &[obs("dot.Slash.ticks", json!(9))]).outcome, Outcome::Contradicted);
        let v = judge(&plan(), &[obs("arsenal.damage", json!(1))]);
        assert_eq!((v.outcome, v.unused.len()), (Outcome::Inconclusive, 1));
    }

    #[test]
    fn spreads_allow_ten_percent_beyond_the_range() {
        let o = |v: f64| Observation { key: "x".into(), value: json!(v), samples: None, note: None };
        let p = json!([6.0, 8.0, 9.0]);
        assert!(agrees(Tol::Spread, &o(9.8), &p).0);
        assert!(agrees(Tol::Spread, &o(5.3), &p).0);
        assert!(!agrees(Tol::Spread, &o(10.0), &p).0);
        assert!(!agrees(Tol::Spread, &o(4.0), &p).0);
        assert!(agrees(Tol::Spread, &o(0.06), &json!([0.035, 0.043, 0.054])).0);
    }

    #[test]
    fn shares_use_the_sample_count() {
        let o = Observation { key: "x".into(), value: json!(55), samples: Some(100), note: None };
        assert!(agrees(Tol::Share, &o, &json!(0.5)).0);
        let o = Observation { key: "x".into(), value: json!(550), samples: Some(1000), note: None };
        assert!(!agrees(Tol::Share, &o, &json!(0.4)).0);
    }
}
