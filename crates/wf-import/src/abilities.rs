//! Ability numbers from each ability's wiki article: the infobox fields
//! energy, strength, duration, range and misc, and the Helminth note.

use crate::fetch::{encode, Fetcher};
use crate::wiki::API;
use anyhow::{Context, Result};
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::LazyLock;
use wf_core::{Ability, AbilityValue, FrameKind, Scaling, Warframe};

/// Article titles to read: every Warframe's abilities.
pub fn titles(frames: &[Warframe]) -> Vec<String> {
    let mut v: Vec<String> = frames
        .iter()
        .filter(|f| f.kind == FrameKind::Warframe)
        .flat_map(|f| f.abilities.iter().map(|a| a.name.clone()))
        .filter(|n| !n.is_empty())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Which frame owns each ability name (the first that lists it).
pub fn owners(frames: &[Warframe]) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for f in frames.iter().filter(|f| f.kind == FrameKind::Warframe) {
        for a in &f.abilities {
            m.entry(a.name.clone()).or_insert_with(|| f.name.clone());
        }
    }
    m
}

/// Requested title -> (resolved title, revision id, content if asked).
pub type Revisions = BTreeMap<String, (String, String, Option<String>)>;

/// Current revisions (and optionally content) of many pages, 50 per call,
/// following redirects. Missing pages are left out.
pub fn fetch_pages(fetcher: &dyn Fetcher, titles: &[String], content: bool) -> Result<Revisions> {
    let mut out = BTreeMap::new();
    for chunk in titles.chunks(if content { 25 } else { 50 }) {
        let t: Vec<String> = chunk.iter().map(|x| encode(x)).collect();
        let prop = if content { "ids%7Ccontent&rvslots=main" } else { "ids" };
        let url = format!(
            "{API}?action=query&prop=revisions&rvprop={prop}&redirects=1&format=json&formatversion=2&titles={}",
            t.join("%7C")
        );
        let v: Value = serde_json::from_slice(&fetcher.get(&url)?).context("wiki API response is not JSON")?;
        // requested -> resolved through normalization and redirects
        let mut resolve: BTreeMap<String, String> = chunk.iter().map(|c| (c.clone(), c.clone())).collect();
        for key in ["normalized", "redirects"] {
            for r in v["query"][key].as_array().into_iter().flatten() {
                let (from, to) = (r["from"].as_str().unwrap_or_default(), r["to"].as_str().unwrap_or_default());
                for target in resolve.values_mut() {
                    if target == from {
                        *target = to.to_string();
                    }
                }
            }
        }
        let mut pages: BTreeMap<String, (String, Option<String>)> = BTreeMap::new();
        for p in v["query"]["pages"].as_array().into_iter().flatten() {
            if p.get("missing").is_some() {
                continue;
            }
            let title = p["title"].as_str().unwrap_or_default().to_string();
            let rev = &p["revisions"][0];
            let Some(id) = rev["revid"].as_i64() else { continue };
            let text = rev["slots"]["main"]["content"].as_str().map(str::to_string);
            pages.insert(title, (id.to_string(), text));
        }
        for (req, title) in resolve {
            if let Some((rev, text)) = pages.get(&title) {
                out.insert(req, (title, rev.clone(), text.clone()));
            }
        }
    }
    Ok(out)
}

/// Templates whose first argument is the text shown: damage types, stats,
/// and links to abilities, frames, weapons, mods ("{{A|Fireball}} heat rate").
static TEMPLATE_D: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{(?:D|DT|Stat|A|WF|Weapon|M|Resource|Focus)\|([^}|]+)[^}]*\}\}").unwrap());
static TEMPLATE_TEXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{text\|[^|}]*\|([^|}]+)[^}]*\}\}").unwrap());
static TEMPLATE_ANY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{[^{}]*\}\}").unwrap());
static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[(?:[^\]|]*\|)?([^\]]*)\]\]").unwrap());
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());
static BR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>").unwrap());
static NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[+-]?\d[\d,]*(?:\.\d+)?|[+-]?\.\d+").unwrap());
/// "150 / 300 / 500 / 800 %", "+100% / +115%", ranges "10-50 / 40-85 %"
/// and counts "5%×1 / 40%×2" at the start of a segment.
static SERIES: LazyLock<Regex> = LazyLock::new(|| {
    let item = r"[+-]?\d[\d,]*(?:\.\d+)?\s*(?:%|m/s|m\b|s\b|x\b|°)?(?:\s*[-–]\s*\d[\d,]*(?:\.\d+)?\s*(?:%|m/s|m\b|s\b|x\b|°)?)?(?:\s*[×x]\s*\d+(?:\.\d+)?)?";
    Regex::new(&format!(r"^\s*((?:{item}\s*/\s*)*{item})\s*(%|m/s|m\b|s\b|x\b|°)?")).unwrap()
});
/// One item of a series: value, range top, count.
static ITEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([+-]?\d[\d,]*(?:\.\d+)?)\s*(?:%|m/s|m\b|s\b|x\b|°)?(?:\s*[-–]\s*(\d[\d,]*(?:\.\d+)?)\s*(?:%|m/s|m\b|s\b|x\b|°)?)?(?:\s*[×x]\s*(\d+(?:\.\d+)?))?").unwrap()
});
/// "5 million": written out, so the "m" is not read as metres.
static MILLION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(\d[\d,]*(?:\.\d+)?)\s*million").unwrap());
/// `{{AbilityU10.3/Tabber | Haste ...}}`: one variant's fields (Reservoirs' motes).
static TABBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\{\{AbilityU10\.3/Tabber\s*\|\s*([^\n|]+?)\s*\n(.*?)\n\s*\}\}").unwrap());
static FIELD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*\|\s*([a-z]+)\s*=(.*)$").unwrap());

fn clean(s: &str) -> String {
    let s = TEMPLATE_D.replace_all(s, "$1");
    let s = TEMPLATE_TEXT.replace_all(&s, "$1");
    let s = TEMPLATE_ANY.replace_all(&s, "");
    let s = LINK.replace_all(&s, "$1");
    let s = TAG.replace_all(&s, "");
    s.replace("&infin;", "∞").replace("&nbsp;", " ").replace("'''", "").replace("''", "").trim().to_string()
}

fn num(s: &str) -> Option<f64> {
    s.replace(',', "").trim().parse().ok()
}

/// One infobox segment ("150 / 300 / 500 / 800 (explosion Blast damage)").
fn segment(seg: &str, scaling: Scaling) -> Option<AbilityValue> {
    let text = clean(seg);
    let text = MILLION
        .replace_all(&text, |c: &regex::Captures| match num(&c[1]) {
            Some(n) => format!("{}", n * 1e6),
            None => c[0].to_string(),
        })
        .to_string();
    if text.is_empty() || text.eq_ignore_ascii_case("n/a") {
        return None;
    }
    // "x 25 / 30 %", "+ 2,250", "=300%", "≥25%": a sign or relation first.
    let (prefix, text) = match text.chars().next() {
        Some(c @ ('x' | '×' | '=' | '≥' | '≤' | '~'))
            if text[c.len_utf8()..].trim_start().starts_with(|d: char| d.is_ascii_digit()) =>
        {
            (c.to_string(), text[c.len_utf8()..].trim_start().to_string())
        }
        Some('+') if text[1..].trim_start().starts_with(|d: char| d.is_ascii_digit()) => {
            (String::new(), format!("+{}", text[1..].trim_start()))
        }
        _ => (String::new(), text),
    };
    let c = SERIES.captures(&text)?;
    let series = c.get(1)?.as_str();
    let mut unit = c.get(2).map(|m| m.as_str().to_string()).unwrap_or_default();
    if unit.is_empty() {
        // "+100% / +115%": the unit sits on each number.
        for u in ["%", "m/s", "m", "s", "x", "°"] {
            if series.contains(u) {
                unit = u.to_string();
                break;
            }
        }
    }
    let items: Vec<(f64, Option<f64>, Option<f64>)> = series
        .split('/')
        .filter_map(|it| ITEM.captures(it.trim()))
        .filter_map(|c| {
            let v = num(&c[1])?;
            Some((v, c.get(2).and_then(|m| num(m.as_str())), c.get(3).and_then(|m| num(m.as_str()))))
        })
        .collect();
    let ranks: Vec<f64> = items.iter().map(|i| i.0).collect();
    if ranks.is_empty() {
        return None;
    }
    let upper = items.iter().any(|i| i.1.is_some()).then(|| items.iter().map(|i| i.1.unwrap_or(i.0)).collect());
    let counts = items.iter().any(|i| i.2.is_some()).then(|| items.iter().map(|i| i.2.unwrap_or(1.0)).collect());
    let mut rest = text[c.get(0)?.end()..].trim();
    // "-2%/s (...)": a per-second percent.
    if unit == "%" {
        if let Some(r) = rest.strip_prefix("/s") {
            unit = "%/s".to_string();
            rest = r.trim();
        }
    }
    let mut label = rest.trim_start_matches('(').trim_end_matches(')').replace(['(', ')'], "").trim().to_string();
    if !prefix.is_empty() {
        label = format!("{prefix} {label}").trim().to_string();
    }
    Some(AbilityValue { label, scaling, ranks, unit, helminth: None, upper, counts, raw: seg.trim().to_string() })
}

/// The infobox's top-level fields (stops at `| info`).
fn fields(text: &str) -> BTreeMap<String, String> {
    let head = match text.find("\n| info") {
        Some(i) => &text[..i],
        None => text,
    };
    let mut m = BTreeMap::new();
    for c in FIELD.captures_iter(head) {
        m.entry(c[1].to_string()).or_insert_with(|| c[2].trim().to_string());
    }
    m
}

/// A field that runs over several lines, anywhere in the article (up to
/// the next top-level `| name =`).
fn long_field(text: &str, name: &str) -> Option<String> {
    let re = Regex::new(&format!(r"(?m)^\s*\|\s*{name}\s*=")).ok()?;
    let start = re.find(text)?.end();
    let rest = &text[start..];
    let end = FIELD.find(rest).map(|m| m.start()).unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

/// (subject, values): "[the energy multiplier] is reduced to [1.3 / ... / 1.6x]".
static REDUCED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)([^.,;*]{0,80}?)\s+(?:is|are)?\s*(?:reduced|changed|lowered|increased) to[^\d+]{0,40}?((?:\+?[\d.,]+\s*[%x]?\s*/\s*)*\+?[\d.,]*\d\s*[%x]?)").unwrap()
});

const STOP: [&str; 9] = ["the", "is", "a", "of", "and", "s", "subsumed", "however", "its"];

/// Lower-case content words, for matching a Helminth note to a value.
fn words(s: &str) -> std::collections::BTreeSet<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .map(|w| w.to_ascii_lowercase())
        .filter(|w| w.len() > 1 && !STOP.contains(&w.as_str()))
        .collect()
}

/// "Ember expends {{Stat|...}}'''75''' [[Energy]]": the article's cost when
/// the infobox gives 0 (Fire Blast's is lowered by Immolation's heat).
static EXPENDS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)expends\s*(?:\{\{[^}]*\}\})?\s*'*\s*([\d.]+)\s*'*\s*\[\[Energy\]\]").unwrap());
/// "'''Energy per target:''' 10" (Inferno).
static PER_TARGET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)Energy per (?:target|enemy):?'*\s*([\d.]+)").unwrap());

static DRAIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)Energy Drain:?'*\s*([\d.]+)\s*(?:s<sup>-1</sup>|/s|energy per second)").unwrap());

/// Parses an ability article. `None` when it has no ability infobox.
pub fn parse(name: &str, frame: Option<&str>, text: &str, locator: &str) -> Option<Ability> {
    if !text.contains("{{AbilityU10") && !text.contains("| energy") {
        return None;
    }
    // Variant tabs (Reservoirs' Vitality, Haste and Shock motes): their
    // values get the tab's name in front ("Haste: fire rate").
    let tabs: Vec<(String, BTreeMap<String, String>)> =
        TABBER.captures_iter(text).map(|c| (clean(&c[1]), fields(&c[2]))).collect();
    let top = TABBER.replace_all(text, "");
    let f = fields(&top);
    let mut values = Vec::new();
    let mut unparsed = Vec::new();
    let mut notes = Vec::new();
    let (mut cost, mut drain) = (None, None);
    if let Some(e) = f.get("energy") {
        for (i, seg) in BR.split(e).enumerate() {
            let t = clean(seg).to_ascii_lowercase();
            let n = NUM.find(&t).and_then(|m| num(m.as_str()));
            if i == 0 && !t.contains("/s") && !t.contains("drain") && !t.contains("per sec") {
                cost = n;
            } else if t.contains("/s") || t.contains("drain") || t.contains("per sec") || t.contains("s⁻¹") {
                drain = n;
            }
        }
    }
    let description = long_field(text, "description").unwrap_or_default();
    if drain.is_none() {
        if let Some(c) = DRAIN.captures(&description) {
            drain = num(&c[1]);
        }
    }
    if cost.is_none_or(|c| c == 0.0) {
        if let Some(c) = EXPENDS.captures(&long_field(text, "info").unwrap_or_default()) {
            cost = num(&c[1]).or(cost);
        }
    }
    let cost_per_target = PER_TARGET.captures(&description).and_then(|c| num(&c[1]));
    let blocks = std::iter::once((String::new(), &f)).chain(tabs.iter().map(|(n, m)| (n.clone(), m)));
    for ((tab, f), (field, scaling)) in blocks.flat_map(|b| {
        [
            ("strength", Scaling::Strength),
            ("duration", Scaling::Duration),
            ("range", Scaling::Range),
            ("misc", Scaling::None),
        ]
        .into_iter()
        .map(move |fs| (b.clone(), fs))
    }) {
        let Some(raw) = f.get(field) else { continue };
        for seg in BR.split(raw) {
            let c = clean(seg);
            if c.is_empty() || c.eq_ignore_ascii_case("n/a") {
                continue;
            }
            match segment(seg, scaling).map(|mut v| {
                if !tab.is_empty() {
                    v.label = format!("{tab}: {}", v.label).trim().to_string();
                }
                v
            }) {
                Some(v) => {
                    if field == "misc" && (v.label.contains("drain") || v.unit == "/s") && drain.is_none() {
                        drain = v.ranks.last().copied();
                    }
                    values.push(v)
                }
                // "Stagger on hit": a behaviour, not a number.
                None if !c.contains(|ch: char| ch.is_ascii_digit()) || c.contains('?') => notes.push(c),
                None => unparsed.push(format!("{field}: {c}")),
            }
        }
    }
    // Helminth: "the energy multiplier is reduced to 1.3 / 1.39 / 1.48 / 1.6x".
    if let Some(h) = long_field(text, "helminth") {
        let h = clean(&h);
        for c in REDUCED.captures_iter(&h) {
            let ranks: Vec<f64> = NUM.find_iter(&c[2]).filter_map(|m| num(m.as_str())).collect();
            let subject = words(&c[1]);
            let unit = if c[2].contains('%') {
                "%"
            } else if c[2].contains('x') {
                "x"
            } else {
                ""
            };
            let candidates: Vec<usize> = (0..values.len())
                .filter(|&i| {
                    let v = &values[i];
                    v.scaling == Scaling::Strength
                        && v.ranks.len() == ranks.len()
                        && (unit.is_empty() || v.unit == unit)
                })
                .collect();
            let best = candidates
                .iter()
                .map(|&i| (words(&values[i].label).intersection(&subject).count(), i))
                .max_by_key(|(n, i)| (*n, std::cmp::Reverse(*i)));
            let pick = match best {
                Some((n, i)) if n > 0 => Some(i),
                _ if candidates.len() == 1 => Some(candidates[0]),
                _ => None,
            };
            if let Some(i) = pick {
                values[i].helminth.get_or_insert(ranks);
            }
        }
    }
    let subsumable = f.get("subsumable").is_some_and(|s| s.trim() == "true");
    Some(Ability {
        channelled: drain.is_some(),
        name: name.to_string(),
        frame: frame.map(str::to_string),
        cost,
        drain,
        cost_per_target,
        subsumable,
        values,
        source: locator.to_string(),
        notes,
        unparsed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROAR: &str = "{{AbilityU10.3\n| name = Roar\n| energy = 75\n| strength = 10 / 15 / 25 / 50 %\n| range = 15 / 20 / 22 / 25 m\n| duration = 30 s\n| subsumable = true\n| info = *Rhino roars\n| helminth = *Subsuming Rhino. **However, Subsumed Roar's damage bonus is reduced to {{Stat|Ability Strength|icon=only}}'''2% / 9% / 15% / 30%'''. More.\n}}";
    const PRIME: &str = "| energy = 100\n| strength = 150 / 300 / 500 / 800 (explosion {{D|Blast}} damage)<br>35% / 40% / 45% / 50% (slow/speed-up)\n| range = 6 / 7 / 8 / 10 m (explosion radius)\n| duration = 2 / 3 / 4 / 6 s (wave duration)<br>10 / 15 / 20 / 30 s (prime duration)\n| misc = 5 m (starting wave radius)<br>20% ({{D|Blast}} status chance)<br>+100% ([[Damage Vulnerability]])\n| info = x";
    const PEACE: &str = "| energy = 25\n| strength = +100% / +115% / +133% / +150% (base damage bonus)\n| range = 15° (minimum {{text||FoV|hover=Field of View}})\n| duration = N/A\n| misc = 50 (base damage)<br/>+150% (ramp up damage bonus)\n| info = x";

    #[test]
    fn tabbed_variants_and_millions() {
        let text = "{{AbilityU10.3\n| name = Reservoirs\n| energy = 25\n\
            | sub = {{AbilityU10.3/Tabber | Vitality\n| strength = 300 (max health)\n}}\n\
            {{AbilityU10.3/Tabber | Haste\n| strength = 20 % (movement speed)<br>30 % (fire rate)\n\
            | duration = 19 / 22 / 26 / 30 s (Mote lifespan)\n}}\n\
            | strength = \n| range = 5 m (Reservoir range)\n\
            | misc = 5 million (spark damage cap)<br>10 m (spark seek range)\n| info = x\n}}";
        let a = parse("Reservoirs", Some("Wisp"), text, "Reservoirs@1").unwrap();
        let v = a.values.iter().find(|v| v.label == "Haste: fire rate").expect("tab value");
        assert_eq!((v.ranks.as_slice(), v.unit.as_str(), v.scaling), ([30.0].as_slice(), "%", Scaling::Strength));
        assert!(a.values.iter().any(|v| v.label == "Vitality: max health"));
        assert!(a.values.iter().any(|v| v.label == "Reservoir range" && v.scaling == Scaling::Range));
        let cap = a.values.iter().find(|v| v.label == "spark damage cap").expect("cap");
        assert_eq!((cap.ranks[0], cap.unit.as_str()), (5e6, ""));
    }

    #[test]
    fn roar_with_helminth_values() {
        let a = parse("Roar", Some("Rhino"), ROAR, "Roar@1").unwrap();
        assert_eq!(a.cost, Some(75.0));
        assert!(a.subsumable);
        let s = a.value("strength").unwrap();
        assert_eq!((s.ranks.clone(), s.unit.as_str(), s.max()), (vec![10.0, 15.0, 25.0, 50.0], "%", 0.5));
        assert_eq!(s.helminth, Some(vec![2.0, 9.0, 15.0, 30.0]));
        assert_eq!(a.value("duration").unwrap().max(), 30.0);
        assert_eq!(a.value("range").unwrap().unit, "m");
    }

    #[test]
    fn helminth_notes_match_labels_and_drain_is_read() {
        let t = "| description = Draw pistols.<br>\n'''Energy Drain:''' 15 s<sup>-1</sup>\n| energy = 50\n| strength = 1000 (self heal on cast)<br/>2 x (energy multiplier)<br/>250 (Viral damage on hit)<br/>+75% (Viral damage buff)\n| info = x\n| helminth = **However, Subsumed Nourish does not heal, the energy multiplier is reduced to {{Stat|Ability Strength|icon=only}}'''1.3x''', and {{D|Viral}} weapon bonus damage is reduced to {{Stat|Ability Strength|icon=only}}'''+45%'''.\n| augment = x";
        let a = parse("Nourish", None, t, "N@1").unwrap();
        assert_eq!(a.drain, Some(15.0));
        assert_eq!(a.value("energy multiplier").unwrap().helminth, Some(vec![1.3]));
        assert_eq!(a.value("Viral damage buff").unwrap().helminth, Some(vec![45.0]));
        assert_eq!(a.value("self heal").unwrap().helminth, None);
    }

    #[test]
    fn labelled_values_across_fields() {
        let a = parse("Molecular Prime", Some("Nova"), PRIME, "MP@1").unwrap();
        assert_eq!(a.value("explosion Blast").unwrap().max(), 800.0);
        assert_eq!(a.value("slow").unwrap().max(), 0.5);
        assert_eq!(a.value("prime duration").unwrap().max(), 30.0);
        let v = a.value("Damage Vulnerability").unwrap();
        assert_eq!((v.scaling, v.max()), (Scaling::None, 1.0));
        assert!(a.unparsed.is_empty(), "{:?}", a.unparsed);
    }

    /// Real infobox segments (Immolation@2823544, Inferno@2821423, Hall of
    /// Mirrors@2836516, Fire Blast@2821422).
    #[test]
    fn ranges_and_counts() {
        let v = segment("10-50 / 20-65 / 30-75 / 40-85 % (damage reduction)", Scaling::Strength).unwrap();
        assert_eq!(
            (v.ranks.clone(), v.upper.clone(), v.unit.as_str()),
            (vec![10.0, 20.0, 30.0, 40.0], Some(vec![50.0, 65.0, 75.0, 85.0]), "%")
        );
        assert_eq!(v.label, "damage reduction");
        let v = segment(
            "200 - 400 / 350 - 500 / 300 - 600 / 350 - 700 ({{D|Heat}} ring damage per second)",
            Scaling::Strength,
        )
        .unwrap();
        assert_eq!(
            (v.ranks.clone(), v.upper.clone()),
            (vec![200.0, 350.0, 300.0, 350.0], Some(vec![400.0, 500.0, 600.0, 700.0]))
        );
        assert_eq!(v.label, "Heat ring damage per second");
        let v = segment("5%×1 / 20%×1 / 22.5%×2 / 40%×2 (ranged weapon damage)", Scaling::Strength).unwrap();
        assert_eq!(
            (v.ranks.clone(), v.counts.clone(), v.unit.as_str()),
            (vec![5.0, 20.0, 22.5, 40.0], Some(vec![1.0, 1.0, 2.0, 2.0]), "%")
        );
        assert_eq!(v.label, "ranged weapon damage");
        let v = segment("50-100% (armor reduction)", Scaling::Strength).unwrap();
        assert_eq!(
            (v.ranks.clone(), v.upper.clone(), v.label.as_str()),
            (vec![50.0], Some(vec![100.0]), "armor reduction")
        );
        // Unchanged: plain series, per-second units and x multipliers.
        let v = segment("-2%/s (heat generation rate reduction for Immolation)", Scaling::None).unwrap();
        assert_eq!((v.ranks.clone(), v.upper.clone()), (vec![-2.0], None));
        // A unit letter only counts as a whole word.
        let v = segment("5% minimum damage reduction", Scaling::None).unwrap();
        assert_eq!((v.unit.as_str(), v.label.as_str()), ("%", "minimum damage reduction"));
        let v = segment("40% status chance", Scaling::None).unwrap();
        assert_eq!(v.label, "status chance");
        let v = segment("0.05x / 0.2x / 0.225x / 0.4x Modified Critical and Status Chance", Scaling::None).unwrap();
        assert_eq!((v.ranks.clone(), v.counts.clone(), v.unit.as_str()), (vec![0.05, 0.2, 0.225, 0.4], None, "x"));
    }

    /// Ember's reworked abilities give "energy = 0" in the infobox; the
    /// article text has the cost (Fire Blast@2821422, Inferno@2821423,
    /// Immolation@2823544, trimmed fixtures).
    #[test]
    fn article_costs_ability_links_and_per_second_percent() {
        let fb = include_str!("../tests/fixtures/wiki/Fire Blast.wiki");
        let a = parse("Fire Blast", Some("Ember"), fb, "Fire Blast@2821422").unwrap();
        assert_eq!((a.cost, a.cost_per_target), (Some(75.0), None));
        let v = a.value("heat generation rate reduction").unwrap();
        assert_eq!((v.unit.as_str(), v.label.as_str()), ("%/s", "heat generation rate reduction for Immolation"));
        let inf = include_str!("../tests/fixtures/wiki/Inferno.wiki");
        let a = parse("Inferno", Some("Ember"), inf, "Inferno@2821423").unwrap();
        assert_eq!((a.cost, a.cost_per_target), (Some(0.0), Some(10.0)));
        assert_eq!(a.value("target cap").unwrap().ranks, vec![10.0]);
        let imm = include_str!("../tests/fixtures/wiki/Immolation.wiki");
        let a = parse("Immolation", Some("Ember"), imm, "Immolation@2823544").unwrap();
        assert_eq!(a.cost, Some(50.0));
        // {{A|...}} links keep their text, so the three per-cast rates differ.
        let labels: Vec<&str> = a.values.iter().map(|v| v.label.as_str()).collect();
        for l in ["Fireball heat rate per cast", "Fire Blast heat rate per cast", "Inferno heat rate per cast"] {
            assert!(labels.contains(&l), "{l} in {labels:?}");
        }
        assert_eq!(a.value("minimum heat generation").unwrap().unit, "%/s");
    }

    #[test]
    fn signed_percent_series_and_degrees() {
        let a = parse("Peacemaker", Some("Mesa"), PEACE, "P@1").unwrap();
        assert_eq!(a.value("base damage bonus").unwrap().max(), 1.5);
        assert_eq!(a.value("ramp").unwrap().max(), 1.5);
        assert_eq!(a.value("minimum").unwrap().unit, "°");
        assert_eq!(a.value("base damage bonus").unwrap().ranks, vec![100.0, 115.0, 133.0, 150.0]);
        // An exact label wins over one that only contains it.
        assert_eq!(a.value("base damage").unwrap().ranks, vec![50.0]);
    }
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct AbilitySync {
    pub checked: usize,
    pub updated: Vec<String>,
    /// Abilities with no article, or an article without an infobox.
    pub missing: Vec<String>,
    /// Ability -> fields the parser could not read.
    pub unparsed: BTreeMap<String, Vec<String>>,
}

/// Ability names whose plain title is a disambiguation or another page.
const DISAMBIG: [&str; 1] = ["Amp"];

pub const ABILITY_MODULE: &str = "Module:Ability/data";

/// Name -> (cost, channelled) from the wiki's ability module.
fn module_costs(fetcher: &dyn Fetcher) -> Result<BTreeMap<String, (Option<f64>, bool)>> {
    let (_, src) = crate::wiki::parse_content(&fetcher.get(&crate::wiki::content_url(ABILITY_MODULE))?)?;
    let v = crate::wiki::eval_module(ABILITY_MODULE, &src)?;
    let mut m = BTreeMap::new();
    if let Value::Object(map) = &v["Ability"] {
        for (k, a) in map {
            m.insert(k.clone(), (a["Cost"].as_f64(), a["IsChanneled"].as_bool().unwrap_or(false)));
        }
    }
    Ok(m)
}

/// Other titles an ability's article may have.
fn alternates(name: &str) -> Vec<String> {
    let plain = name.replace(['’', '‘'], "'");
    let mut v = vec![format!("{plain} (Ability)")];
    if plain != name {
        v.insert(0, plain);
    }
    v
}

/// Refreshes stored ability numbers: one revision check per 50 articles,
/// then content only for the articles whose revision changed.
/// Bumped when `parse` reads articles differently: stored abilities are
/// then parsed again even if their revisions did not change.
/// 3: ranges ("10-50 %") and counts ("20%×4"); unit letters only as words.
/// 4: the article's cost when the infobox gives 0, energy per target,
/// ability and frame links kept in labels, "%/s" units.
pub const PARSER_VERSION: &str = "4";
const PARSER_KEY: &str = "ability parser";

pub fn sync(store: &wf_store::Store, fetcher: &dyn Fetcher, force: bool) -> Result<AbilitySync> {
    let reparse = store.sync_hash(wf_core::SourceKind::Wiki, PARSER_KEY)?.as_deref() != Some(PARSER_VERSION);
    let force = force || reparse;
    let frames: Vec<Warframe> = store.all_warframes()?;
    let owner = owners(&frames);
    let names = titles(&frames);
    let stored = store.ability_revisions()?;
    let mut revs = fetch_pages(fetcher, &names, false)?;
    // Disambiguation pages ("Amp") and typographic quotes need another title.
    let retry: Vec<(String, String)> = names
        .iter()
        .filter(|n| !revs.contains_key(*n) || DISAMBIG.contains(&n.as_str()))
        .flat_map(|n| alternates(n).into_iter().map(move |a| (n.clone(), a)))
        .collect();
    let alt_titles: Vec<String> = retry.iter().map(|(_, a)| a.clone()).collect();
    let found = fetch_pages(fetcher, &alt_titles, false)?;
    for (name, alt) in &retry {
        if let Some(hit) = found.get(alt) {
            revs.insert(name.clone(), hit.clone());
        }
    }
    let mut out = AbilitySync { checked: names.len(), ..Default::default() };
    out.missing = names.iter().filter(|n| !revs.contains_key(*n)).cloned().collect();
    let changed: Vec<(String, String)> = revs
        .iter()
        .filter(|(n, (_, r, _))| force || stored.get(*n) != Some(r))
        .map(|(n, (t, _, _))| (n.clone(), t.clone()))
        .collect();
    let titles: Vec<String> = changed.iter().map(|(_, t)| t.clone()).collect();
    let pages = fetch_pages(fetcher, &titles, true)?;
    let costs = if changed.is_empty() { BTreeMap::new() } else { module_costs(fetcher).unwrap_or_default() };
    for (name, title) in changed {
        let Some((title, rev, Some(text))) = pages.get(&title).cloned() else {
            out.missing.push(name);
            continue;
        };
        match parse(&name, owner.get(&name).map(String::as_str), &text, &format!("{title}@{rev}")) {
            Some(mut a) => {
                if let Some((cost, channelled)) = costs.get(&name) {
                    if a.cost.is_none() {
                        a.cost = *cost;
                    }
                    a.channelled = *channelled || a.drain.is_some();
                }
                if !a.unparsed.is_empty() {
                    out.unparsed.insert(name.clone(), a.unparsed.clone());
                }
                store.put_ability(&a, &title, &rev)?;
                out.updated.push(name);
            }
            None => out.missing.push(name),
        }
    }
    store.set_sync_hash(wf_core::SourceKind::Wiki, PARSER_KEY, PARSER_VERSION)?;
    Ok(out)
}
