//! The tag graph: a link runs from a part that produces a tag to a part
//! that uses it (feeds), or to a part whose use another part works against
//! (hinders).

use crate::{Part, PartKind, Tag, Tagged};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Feeds,
    Hinders,
}

#[derive(Debug, Clone, Serialize)]
pub struct Link {
    pub from: Part,
    pub to: Part,
    pub kind: LinkKind,
    /// The tags that carry the link.
    pub tags: Vec<Tag>,
    /// Every tag is generic (damage buffs, Vulnerability): true of most pairs.
    pub generic: bool,
}

impl Link {
    pub fn describe(&self) -> String {
        let verb = match self.kind {
            LinkKind::Feeds => "feeds",
            LinkKind::Hinders => "works against",
        };
        let tags: Vec<&str> = self.tags.iter().map(Tag::as_str).collect();
        format!("{} {verb} {} ({})", self.from, self.to, tags.join(", "))
    }
}

/// Every link among these parts (a part never links to itself).
pub fn links(parts: &[Tagged]) -> Vec<Link> {
    let mut by: BTreeMap<(Part, Part, LinkKind), Vec<Tag>> = BTreeMap::new();
    for p in parts {
        for q in parts {
            if p.part == q.part {
                continue;
            }
            for u in &q.uses {
                for t in &p.produces {
                    if u.matches(t) {
                        let e = by.entry((p.part.clone(), q.part.clone(), LinkKind::Feeds)).or_default();
                        if !e.contains(t) {
                            e.push(t.clone());
                        }
                    }
                }
                for h in &p.hinders {
                    if u.matches(h) {
                        let e = by.entry((p.part.clone(), q.part.clone(), LinkKind::Hinders)).or_default();
                        if !e.contains(h) {
                            e.push(h.clone());
                        }
                    }
                }
            }
        }
    }
    by.into_iter()
        .map(|((from, to, kind), tags)| {
            let generic = tags.iter().all(Tag::generic);
            Link { from, to, kind, tags, generic }
        })
        .collect()
}

/// Links grouped by unordered pair, specific ones first.
pub fn pairs(links: &[Link]) -> Vec<(Part, Part, Vec<Link>)> {
    let mut by: BTreeMap<(Part, Part), Vec<Link>> = BTreeMap::new();
    for l in links {
        let key = if l.from <= l.to { (l.from.clone(), l.to.clone()) } else { (l.to.clone(), l.from.clone()) };
        by.entry(key).or_default().push(l.clone());
    }
    let mut v: Vec<_> = by.into_iter().map(|((a, b), ls)| (a, b, ls)).collect();
    v.sort_by_key(|(_, _, ls)| std::cmp::Reverse(ls.iter().filter(|l| !l.generic).count()));
    v
}

/// Who produces and who uses a mechanic (`proc:heat`, `slow`, `kill`).
#[derive(Debug, Clone, Serialize)]
pub struct Mechanic {
    pub tag: Tag,
    pub producers: Vec<Part>,
    pub users: Vec<Part>,
    pub hindered_by: Vec<Part>,
}

pub fn mechanic(parts: &[Tagged], tag: &Tag) -> Mechanic {
    let pick = |f: &dyn Fn(&Tagged) -> bool| parts.iter().filter(|p| f(p)).map(|p| p.part.clone()).collect();
    Mechanic {
        tag: tag.clone(),
        producers: pick(&|p| p.produces.iter().any(|t| tag.matches(t) || t.matches(tag))),
        users: pick(&|p| p.uses.iter().any(|u| u.matches(tag) || tag.matches(u))),
        hindered_by: pick(&|p| p.hinders.iter().any(|h| h == tag)),
    }
}

/// A partner for one item, from a universe of candidates.
#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub part: Part,
    pub links: Vec<Link>,
    /// Links through specific tags (procs, kills, slow), not generic ones.
    pub specific: usize,
    pub hinders: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_simulated: Vec<String>,
}

/// Candidates linked to `item`, most specific links first; generic-only
/// links are dropped unless `keep_generic`.
pub fn candidates(item: &Tagged, universe: &[Tagged], keep_generic: bool) -> Vec<Candidate> {
    let mut out = Vec::new();
    for c in universe {
        if c.part == item.part
            || (c.part.kind == item.part.kind && c.part.kind == PartKind::Weapon)
            || c.misfits(item)
            || item.misfits(c)
        {
            continue;
        }
        let ls = links(&[item.clone(), c.clone()]);
        let specific = ls.iter().filter(|l| !l.generic).count();
        if ls.is_empty() || (specific == 0 && !keep_generic) {
            continue;
        }
        let hinders = ls.iter().filter(|l| l.kind == LinkKind::Hinders).count();
        out.push(Candidate {
            part: c.part.clone(),
            specific,
            hinders,
            not_simulated: c.not_simulated.clone(),
            links: ls,
        });
    }
    out.sort_by(|a, b| b.specific.cmp(&a.specific).then(a.part.cmp(&b.part)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tagged(kind: PartKind, name: &str, produces: &[&str], uses: &[&str], hinders: &[&str]) -> Tagged {
        let mut t = Tagged::new(Part::new(kind, name));
        produces.iter().for_each(|x| t.produce(*x));
        uses.iter().for_each(|x| t.use_(*x));
        hinders.iter().for_each(|x| t.hinder(*x));
        t
    }

    /// Null Star's Heat procs feed Cascadia Flare; Molecular Prime's slow
    /// works against Cordon; Roar's buff feeds the weapon (generic).
    #[test]
    fn links_follow_the_tags() {
        let parts = vec![
            tagged(PartKind::Weapon, "Furis", &["proc:heat", "kill"], &["buff:*"], &[]),
            tagged(PartKind::Cast, "Null Star", &["proc:heat"], &[], &[]),
            tagged(PartKind::Arcane, "Cascadia Flare", &[], &["proc:heat"], &[]),
            tagged(PartKind::Cast, "Roar", &["buff:faction"], &[], &[]),
            tagged(PartKind::Cast, "Molecular Prime", &["slow"], &[], &["enemy_movement"]),
            tagged(PartKind::Cast, "Cordon", &[], &["enemy_movement"], &[]),
        ];
        let ls = links(&parts);
        let find = |a: &str, b: &str| ls.iter().find(|l| l.from.name == a && l.to.name == b);
        assert!(find("Null Star", "Cascadia Flare").is_some_and(|l| !l.generic));
        assert!(find("Furis", "Cascadia Flare").is_some());
        assert!(find("Roar", "Furis").is_some_and(|l| l.generic));
        assert_eq!(find("Molecular Prime", "Cordon").map(|l| l.kind), Some(LinkKind::Hinders));
        assert!(find("Cascadia Flare", "Null Star").is_none());
        let ps = pairs(&ls);
        assert!(ps[0].2.iter().any(|l| !l.generic));
        let m = mechanic(&parts, &crate::Tag::new("proc:heat"));
        assert_eq!((m.producers.len(), m.users.len()), (2, 1));
        let c = candidates(&parts[2], &parts, false);
        assert_eq!(c.iter().map(|c| c.part.name.as_str()).collect::<Vec<_>>(), ["Furis", "Null Star"]);
    }
}
