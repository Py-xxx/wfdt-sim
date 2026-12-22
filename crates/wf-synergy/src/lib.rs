//! Synergies (spec, "Synergies"): every part of a loadout is tagged with
//! what it produces (Heat procs, kills, a crit-chance buff, slow) and what
//! it uses; the tags link parts into a graph; the simulator measures each
//! link as the interaction between two parts in the same fight.
//!
//! - [`tags`] derives the tags from data the engine already has (mod
//!   conditions, weapon status odds, ability script outcomes, precepts).
//! - [`hand`] holds the links that can't be derived, each with its wiki
//!   source.
//! - [`graph`] finds links and candidates.
//! - [`measure`] runs the fights: a pair's value and a loadout audit.

pub mod graph;
pub mod hand;
pub mod measure;
pub mod tags;

use serde::{Deserialize, Serialize};
use std::fmt;

/// What a part produces or uses: `proc:heat`, `kill`, `status_variety`,
/// `buff:crit_chance`. A trailing `*` in a use matches any tag with that
/// prefix (`buff:*`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Tag(pub String);

impl Tag {
    pub fn new(s: impl Into<String>) -> Tag {
        Tag(s.into().to_ascii_lowercase())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this use (possibly ending in `*`) matches a produced tag.
    pub fn matches(&self, produced: &Tag) -> bool {
        match self.0.strip_suffix('*') {
            Some(prefix) => produced.0.starts_with(prefix),
            None => self.0 == produced.0,
        }
    }

    /// Links through these tags hold for nearly any pair (every weapon
    /// uses damage buffs), so they rank below specific ones.
    pub fn generic(&self) -> bool {
        let s = self.0.as_str();
        s.starts_with("buff:") || matches!(s, "vulnerability" | "hit" | "survival" | "energy_cost")
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The kinds of parts a loadout is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartKind {
    /// The weapon that fires (never removed when measuring).
    Weapon,
    /// A weapon mod or arcane.
    Mod,
    Arcane,
    /// One planned ability cast.
    Cast,
    FrameMod,
    FrameArcane,
    /// The whole companion.
    Companion,
    CompanionMod,
    Precept,
    /// A carried weapon: `primary`, `secondary` or `melee`.
    Carried,
    /// The whole Warframe.
    Frame,
}

impl PartKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PartKind::Weapon => "weapon",
            PartKind::Mod => "mod",
            PartKind::Arcane => "arcane",
            PartKind::Cast => "cast",
            PartKind::FrameMod => "frame_mod",
            PartKind::FrameArcane => "frame_arcane",
            PartKind::Companion => "companion",
            PartKind::CompanionMod => "companion_mod",
            PartKind::Precept => "precept",
            PartKind::Carried => "carried",
            PartKind::Frame => "frame",
        }
    }

    fn parse(s: &str) -> Option<PartKind> {
        Some(match s.trim().to_ascii_lowercase().replace([' ', '-'], "_").as_str() {
            "weapon" => PartKind::Weapon,
            "mod" => PartKind::Mod,
            "arcane" => PartKind::Arcane,
            "cast" | "ability" => PartKind::Cast,
            "frame_mod" => PartKind::FrameMod,
            "frame_arcane" => PartKind::FrameArcane,
            "companion" => PartKind::Companion,
            "companion_mod" => PartKind::CompanionMod,
            "precept" => PartKind::Precept,
            "carried" => PartKind::Carried,
            "frame" | "warframe" => PartKind::Frame,
            _ => return None,
        })
    }
}

/// One part of a loadout: `cast: Roar`, `arcane: Cascadia Flare`,
/// `companion: Adarza Kavat`, `carried: primary`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Part {
    pub kind: PartKind,
    pub name: String,
}

impl Part {
    pub fn new(kind: PartKind, name: impl Into<String>) -> Part {
        Part { kind, name: name.into() }
    }

    /// `"cast: Roar"` or `"cast:Roar"`; a bare name is not enough (a mod and
    /// an arcane can share it).
    pub fn parse(s: &str) -> Result<Part, String> {
        let (k, n) = s.split_once(':').ok_or_else(|| {
            format!(
                "part {s:?}: write it as kind: name, e.g. \"cast: Roar\", \"arcane: Cascadia Flare\", \"companion\""
            )
        })?;
        let kind = PartKind::parse(k).ok_or_else(|| format!("part {s:?}: unknown kind {k:?}"))?;
        Ok(Part::new(kind, n.trim()))
    }

    pub fn label(&self) -> String {
        format!("{}: {}", self.kind.as_str(), self.name)
    }
}

impl fmt::Display for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

/// A part and its tags.
#[derive(Debug, Clone, Serialize)]
pub struct Tagged {
    pub part: Part,
    pub produces: Vec<Tag>,
    pub uses: Vec<Tag>,
    /// Tags this part works against (slow hinders `enemy_movement`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hinders: Vec<Tag>,
    /// Wiki pages behind hand-tagged links.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    /// What the simulator does not model about this part.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_simulated: Vec<String>,
    /// What it goes on, for weapon mods and arcanes (`primary`, `shotgun`,
    /// `melee`); for a weapon, what it is (`primary`, `rifle`). Empty: anything.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fits: Vec<String>,
}

impl Tagged {
    pub fn new(part: Part) -> Tagged {
        Tagged {
            part,
            produces: vec![],
            uses: vec![],
            hinders: vec![],
            sources: vec![],
            not_simulated: vec![],
            fits: vec![],
        }
    }

    pub fn produce(&mut self, t: impl Into<String>) {
        let t = Tag::new(t);
        if !self.produces.contains(&t) {
            self.produces.push(t);
        }
    }

    pub fn use_(&mut self, t: impl Into<String>) {
        let t = Tag::new(t);
        if !self.uses.contains(&t) {
            self.uses.push(t);
        }
    }

    pub fn hinder(&mut self, t: impl Into<String>) {
        let t = Tag::new(t);
        if !self.hinders.contains(&t) {
            self.hinders.push(t);
        }
    }

    /// A weapon mod or arcane that can't go on this weapon (a Melee arcane
    /// on a pistol): no link between them is real.
    pub fn misfits(&self, weapon: &Tagged) -> bool {
        let gear = matches!(self.part.kind, PartKind::Mod | PartKind::Arcane | PartKind::FrameArcane);
        weapon.part.kind == PartKind::Weapon
            && gear
            && !self.fits.is_empty()
            && !self.fits.iter().any(|f| weapon.fits.contains(f))
    }

    pub fn is_empty(&self) -> bool {
        self.produces.is_empty() && self.uses.is_empty() && self.hinders.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_parse_and_tags_match() {
        let p = Part::parse("arcane: Cascadia Flare").unwrap();
        assert_eq!((p.kind, p.name.as_str()), (PartKind::Arcane, "Cascadia Flare"));
        assert!(Part::parse("Roar").is_err());
        assert!(Tag::new("buff:*").matches(&Tag::new("buff:crit_chance")));
        assert!(!Tag::new("proc:heat").matches(&Tag::new("proc:cold")));
        assert!(Tag::new("buff:faction").generic() && !Tag::new("proc:heat").generic());
    }
}
