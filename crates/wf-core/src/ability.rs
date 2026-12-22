//! Warframe abilities with their numbers, as the wiki's ability articles
//! list them (infobox fields energy, strength, duration, range, misc).

use serde::{Deserialize, Serialize};

/// Which Warframe stat scales a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scaling {
    Strength,
    Duration,
    Range,
    Efficiency,
    /// Listed under misc: does not scale.
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbilityValue {
    /// The infobox's label, cleaned ("explosion Blast damage"); empty when
    /// the field has a single unlabelled value.
    pub label: String,
    pub scaling: Scaling,
    /// One value per ability rank as displayed (50 for 50%).
    pub ranks: Vec<f64>,
    /// "%", "m", "s", "x", "°" or empty.
    pub unit: String,
    /// The Helminth version's ranks where the article states them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub helminth: Option<Vec<f64>>,
    /// The top of each rank's range ("10-50 / ... / 40-85 %": 50 ... 85),
    /// when the article gives ranges; `ranks` holds the bottom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upper: Option<Vec<f64>>,
    /// Counts written after each value ("5%×1 / ... / 40%×2": 1 ... 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<Vec<f64>>,
    /// The infobox text it came from.
    pub raw: String,
}

impl AbilityValue {
    /// Max-rank value; percentages as fractions (50% -> 0.5).
    pub fn max(&self) -> f64 {
        let v = self.ranks.last().copied().unwrap_or(0.0);
        if self.unit == "%" {
            v / 100.0
        } else {
            v
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ability {
    pub name: String,
    /// Warframe that has it (not the Helminth version).
    pub frame: Option<String>,
    /// Energy cost at max rank, before efficiency.
    pub cost: Option<f64>,
    /// Energy per second while active (channelled abilities).
    pub drain: Option<f64>,
    /// Energy per enemy affected, on top of `cost` (Inferno: 10 a target).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_per_target: Option<f64>,
    /// Toggled on and kept up by an energy drain.
    #[serde(default)]
    pub channelled: bool,
    pub subsumable: bool,
    pub values: Vec<AbilityValue>,
    /// `Roar@2830001`: article title and revision.
    pub source: String,
    /// Listed behaviours without numbers ("Stagger on hit"), and values
    /// the wiki leaves unknown ("? m/s").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// Fields the parser could not read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unparsed: Vec<String>,
}

impl Ability {
    /// The first value whose label contains `part` (case-insensitive),
    /// or the only value of a field when `part` names the field
    /// ("strength", "duration", "range").
    pub fn value(&self, part: &str) -> Option<&AbilityValue> {
        let p = part.to_ascii_lowercase();
        let field = match p.as_str() {
            "strength" => Some(Scaling::Strength),
            "duration" => Some(Scaling::Duration),
            "range" => Some(Scaling::Range),
            _ => None,
        };
        // "range" names the field's unlabelled value before "spark seek range".
        if let Some(f) = field {
            if let Some(v) = self.values.iter().find(|v| v.scaling == f && v.label.is_empty()) {
                return Some(v);
            }
        }
        // An exact label wins over one that merely contains it ("Heat:" vs
        // "Heat: Health bonus").
        if let Some(v) = self.values.iter().find(|v| v.label.to_ascii_lowercase() == p) {
            return Some(v);
        }
        self.values.iter().find(|v| v.label.to_ascii_lowercase().contains(&p)).or_else(|| {
            let field = match p.as_str() {
                "strength" => Scaling::Strength,
                "duration" => Scaling::Duration,
                "range" => Scaling::Range,
                _ => return None,
            };
            self.values.iter().find(|v| v.scaling == field)
        })
    }
}
