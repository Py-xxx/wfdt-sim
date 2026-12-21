//! The wiki's Condition Overload (Mechanic) page: per-attack tables of how
//! "+X% per status" bonuses apply. Only attacks that differ from the default
//! are listed; each row gives the behaviour (Adding, Multiplying, N/A) and
//! the bonus relative to the attack's base damage.

use wf_core::{CoBehavior, CoBonus};

pub const CO_PAGE: &str = "Condition Overload (Mechanic)";

/// One row of the page's attack catalog.
#[derive(Debug, Clone, PartialEq)]
pub struct CoRow {
    /// Table heading: Primaries, Secondaries, Melees, Archguns, ...
    pub section: String,
    /// Weapon names the row covers (`Braton/Braton Prime/...`).
    pub weapons: Vec<String>,
    pub attack: String,
    /// The row's attack type says AoE.
    pub aoe: bool,
    /// The attack's unmodded damage, when the table gives it.
    pub damage: Option<f64>,
    pub bonus: CoBonus,
}

/// Parses every per-weapon table of the attack catalog (the stance table is
/// per combo, not per weapon, and is skipped).
pub fn parse_page(text: &str) -> Vec<CoRow> {
    let start = text.find("==Attack Catalog==").unwrap_or(0);
    let end = text[start..].find("==Patch History==").map(|e| start + e).unwrap_or(text.len());
    let catalog = &text[start..end];
    let mut rows = Vec::new();
    let mut section = String::new();
    let mut rest = catalog;
    while let Some(open) = rest.find("{|") {
        if let Some(h) = last_heading(&rest[..open]) {
            section = h;
        }
        let Some(close) = rest[open..].find("\n|}") else { break };
        let table = &rest[open..open + close];
        rest = &rest[open + close + 3..];
        parse_table(&section, table, &mut rows);
    }
    rows
}

fn last_heading(text: &str) -> Option<String> {
    text.lines().rev().find_map(|l| {
        let t = l.trim();
        (t.starts_with("===") && t.ends_with("===")).then(|| t.trim_matches('=').trim().to_string())
    })
}

#[derive(Default)]
struct Columns {
    attack: Option<usize>,
    kind: Option<usize>,
    damage: Option<usize>,
    relative: Option<usize>,
    behavior: Option<usize>,
    notes: Option<usize>,
}

fn parse_table(section: &str, table: &str, out: &mut Vec<CoRow>) {
    let mut chunks = table.split("\n|-");
    let mut header: Vec<String> = Vec::new();
    let mut cells_rows: Vec<Vec<String>> = Vec::new();
    for chunk in chunks.by_ref() {
        for line in chunk.lines() {
            let l = line.trim();
            if let Some(h) = l.strip_prefix('!') {
                header.extend(h.split("!!").map(|c| c.trim().to_string()));
            }
        }
        let cells = row_cells(chunk);
        if !cells.is_empty() {
            cells_rows.push(cells);
        }
    }
    if header.iter().any(|h| h.eq_ignore_ascii_case("Stance")) || header.is_empty() {
        return;
    }
    let find = |f: &dyn Fn(&str) -> bool| header.iter().position(|h| f(&h.to_ascii_lowercase()));
    let cols = Columns {
        attack: find(&|h| h.starts_with("attack name")),
        kind: find(&|h| h.contains("type") && !h.contains("behavior")),
        damage: find(&|h| {
            (h.contains("unmodded damage") || h == "base attack damage" || h == "attack damage") && !h.contains("bonus")
        }),
        relative: find(&|h| h.contains("relative")),
        behavior: find(&|h| h.contains("behavior")),
        notes: find(&|h| h == "notes"),
    };
    for cells in cells_rows {
        if let Some(row) = parse_row(section, &cols, &cells) {
            out.push(row);
        }
    }
}

/// Cells of one wikitable row: `|a||b` and one cell per `|a` line.
fn row_cells(chunk: &str) -> Vec<String> {
    let mut cells = Vec::new();
    for line in chunk.lines() {
        let l = line.trim();
        if l.starts_with("{|") || l.starts_with('!') || l.starts_with("|}") || l.starts_with("|-") {
            continue;
        }
        if let Some(body) = l.strip_prefix('|') {
            cells.extend(body.split("||").map(|c| c.trim().to_string()));
        }
    }
    cells
}

fn parse_row(section: &str, cols: &Columns, cells: &[String]) -> Option<CoRow> {
    let get = |i: Option<usize>| i.and_then(|i| cells.get(i)).map(String::as_str);
    let weapons = weapon_names(cells.first()?);
    if weapons.is_empty() {
        return None;
    }
    let attack = clean(get(cols.attack.or(Some(1)))?);
    let kind = get(cols.kind).unwrap_or("");
    let behavior_text = get(cols.behavior).unwrap_or("").to_ascii_lowercase();
    let relative = get(cols.relative).and_then(first_percent);
    let behavior = if behavior_text.starts_with("multiplying") {
        CoBehavior::Multiplying
    } else if behavior_text.starts_with("adding") {
        CoBehavior::Adding
    } else {
        CoBehavior::None
    };
    let (behavior, ratio) = match (behavior, relative) {
        (CoBehavior::None, _) | (_, Some(0.0)) => (CoBehavior::None, 0.0),
        (b, r) => (b, r.unwrap_or(1.0)),
    };
    let note = get(cols.notes).map(clean).filter(|n| !n.is_empty());
    let aoe = kind.to_ascii_lowercase().contains("aoe");
    Some(CoRow {
        section: section.to_string(),
        weapons,
        attack,
        aoe,
        damage: get(cols.damage).and_then(first_number),
        bonus: CoBonus { behavior, ratio, direct_target_only: false, note },
    })
}

/// `{{Weapon|Braton}}/{{Weapon|Mk1-Braton|Mk1}}` -> [Braton, Mk1-Braton];
/// `[[Exodia Contagion]]` -> [Exodia Contagion].
fn weapon_names(cell: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = cell;
    while let Some(i) = rest.find("{{Weapon|") {
        let after = &rest[i + 9..];
        let end = after.find("}}").unwrap_or(after.len());
        let name = after[..end].split('|').next().unwrap_or("").trim();
        if !name.is_empty() {
            out.push(name.to_string());
        }
        rest = &after[end..];
    }
    if out.is_empty() {
        let c = clean(cell);
        if !c.is_empty() {
            out.push(c);
        }
    }
    out
}

/// Strips templates and links to their visible text.
pub fn clean(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    loop {
        let t = rest.find("{{");
        let l = rest.find("[[");
        let (i, close, is_template) = match (t, l) {
            (Some(t), Some(l)) if l < t => (l, "]]", false),
            (Some(t), _) => (t, "}}", true),
            (None, Some(l)) => (l, "]]", false),
            (None, None) => break,
        };
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let end = after.find(close).unwrap_or(after.len());
        let parts: Vec<&str> = after[..end].split('|').collect();
        // Templates: {{M|Name}} shows Name, {{Weapon|Name|Label}} shows Label;
        // links show their last part.
        let shown = if is_template { parts.get(2).or(parts.get(1)) } else { parts.last() };
        out.push_str(shown.copied().unwrap_or(""));
        rest = &after[(end + 2).min(after.len())..];
    }
    out.push_str(rest);
    out.replace("'''", "").replace("''", "").trim().to_string()
}

fn first_number(s: &str) -> Option<f64> {
    let start = s.find(|c: char| c.is_ascii_digit())?;
    let num: String = s[start..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    num.parse().ok()
}

fn first_percent(s: &str) -> Option<f64> {
    let p = s.find('%')?;
    first_number(&s[..p + 1]).map(|v| v / 100.0)
}

// ------------------------------------------------------------ matching

/// Coarse kinds an attack name describes, for matching page rows to our
/// attack names ("Main-fire" vs "Auto", "Incarnon Mode" vs "Incarnon Form").
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Kinds {
    pub incarnon: bool,
    pub aoe: bool,
    pub alt: bool,
    /// Some(true) charged, Some(false) uncharged or quick.
    pub charged: Option<bool>,
}

pub fn kinds(name: &str) -> Kinds {
    let lower = name.to_ascii_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |w: &str| words.contains(&w);
    const AOE: [&str; 9] =
        ["radial", "aoe", "cloud", "explosion", "detonation", "strikes", "tendrils", "field", "appendages"];
    Kinds {
        incarnon: has("incarnon"),
        aoe: words.iter().any(|w| AOE.contains(w)),
        alt: has("alt") || has("alternate") || has("secondary") || has("throw"),
        charged: if has("uncharged") || has("quick") {
            Some(false)
        } else if has("charged") || has("charge") {
            Some(true)
        } else {
            None
        },
    }
}

/// An attack of ours, reduced to what matching needs.
pub struct Candidate<'a> {
    pub name: &'a str,
    pub index: usize,
    pub kinds: Kinds,
    pub total_damage: f64,
}

/// Picks the attacks a page row means; empty when it is unclear.
/// Signals: same name, same unmodded damage (within 2%), compatible kinds.
/// Usually one attack; a "does not apply" row whose damage fits several
/// equally covers them all (Castanas' two detonations).
pub fn match_attack(row: &CoRow, candidates: &[Candidate]) -> Vec<usize> {
    let rk = kinds(&row.attack);
    let rk = Kinds { aoe: rk.aoe || row.aoe, ..rk };
    let lower = row.attack.to_ascii_lowercase();
    let main =
        lower.starts_with("normal attack") || lower.starts_with("main-fire") || lower.starts_with("primary fire");
    let same_damage = |c: &Candidate| {
        row.damage.filter(|d| *d > 0.0).is_some_and(|d| c.total_damage > 0.0 && (c.total_damage - d).abs() / d < 0.02)
    };
    // A weapon with one attack of the listed damage: that attack.
    if candidates.len() == 1 && same_damage(&candidates[0]) {
        return vec![candidates[0].index];
    }
    let mut scored: Vec<(i32, usize, bool)> = candidates
        .iter()
        .map(|c| {
            let mut s = 0;
            if c.name.eq_ignore_ascii_case(&row.attack) {
                s += 10;
            }
            if same_damage(c) {
                s += 5;
            }
            let conflict = rk.incarnon != c.kinds.incarnon
                || rk.aoe != c.kinds.aoe
                || matches!((rk.charged, c.kinds.charged), (Some(a), Some(b)) if a != b);
            let covers = (!rk.alt || c.kinds.alt) && (rk.charged.is_none() || rk.charged == c.kinds.charged);
            if conflict {
                s -= 5;
            } else if rk == c.kinds {
                s += 3;
            } else if covers {
                s += 1;
            }
            if main && c.index == 0 && !c.kinds.aoe {
                s += 2;
            }
            let specific = rk.incarnon || rk.aoe || rk.alt || rk.charged.is_some();
            (s, c.index, !conflict && covers && specific)
        })
        .collect();
    scored.sort_by_key(|s| std::cmp::Reverse(s.0));
    let Some(&(best, idx, covers)) = scored.first() else { return vec![] };
    let tied: Vec<usize> = scored.iter().filter(|s| s.0 == best).map(|s| s.1).collect();
    if tied.len() == 1 {
        return if best >= 3 || (best >= 1 && covers) { vec![idx] } else { vec![] };
    }
    let all_same_damage = tied.iter().all(|i| candidates.iter().any(|c| c.index == *i && same_damage(c)));
    if row.bonus.behavior == CoBehavior::None && best >= 3 && all_same_damage {
        return tied;
    }
    vec![]
}

// ------------------------------------------------------------ merging

use crate::merge::{Agree, Ctx};
use std::collections::BTreeMap;
use wf_core::{EntityKind, SourceKind, SourceRef, TriggerType, Weapon};

impl Agree for CoBonus {
    fn agree(&self, o: &Self) -> bool {
        self.behavior == o.behavior
            && wf_core::num::approx_eq(self.ratio, o.ratio)
            && self.direct_target_only == o.direct_target_only
    }
}

/// Sets `Attack::co` on every attack a page row matches. Rows that name no
/// weapon we have, or no clear attack, are reported in the notes.
pub fn apply(ctx: &mut Ctx, weapons: &mut [Weapon], rows: &[CoRow], locator: &str) {
    let src = SourceRef::new(SourceKind::Wiki, locator);
    let mut by_name: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, w) in weapons.iter().enumerate() {
        by_name.entry(w.name.to_ascii_lowercase()).or_default().push(i);
    }
    let (mut applied, mut no_weapon, mut unclear, mut repeated) = (0, Vec::new(), Vec::new(), 0);
    for row in rows {
        for name in &row.weapons {
            let Some(idxs) = by_name.get(&name.to_ascii_lowercase()) else {
                no_weapon.push(format!("{name} ({})", row.attack));
                continue;
            };
            for &wi in idxs {
                let w = &mut weapons[wi];
                let candidates: Vec<Candidate> = w
                    .attacks
                    .iter()
                    .enumerate()
                    .map(|(i, a)| {
                        let k = kinds(&a.name);
                        Candidate {
                            name: &a.name,
                            index: i,
                            kinds: Kinds {
                                incarnon: k.incarnon || a.form == wf_core::AttackForm::Incarnon,
                                aoe: k.aoe || a.is_aoe() || a.parent.is_some(),
                                ..k
                            },
                            total_damage: wf_core::total_damage(&a.damage.value),
                        }
                    })
                    .collect();
                let matched = match_attack(row, &candidates);
                if matched.is_empty() {
                    unclear.push(format!("{} ({})", w.name, row.attack));
                    continue;
                }
                for ai in matched {
                    let attack = &w.attacks[ai];
                    if attack.co.is_some() {
                        repeated += 1;
                        continue;
                    }
                    let beam = w.trigger.as_ref().is_some_and(|t| t.value == TriggerType::Held);
                    let aoe = row.aoe || attack.is_aoe() || attack.parent.is_some();
                    let mut bonus = row.bonus.clone();
                    // Explosions and clouds give the bonus to the enemy the shot
                    // hit directly; beam AoE reaches everyone it touches.
                    bonus.direct_target_only = aoe && bonus.behavior != CoBehavior::None && !beam;
                    let field = format!("attacks[{ai}].co");
                    let id = w.id.clone();
                    w.attacks[ai].co = ctx.pick(EntityKind::Weapon, &id, &field, vec![(&src, Some(bonus))]);
                    applied += 1;
                }
            }
        }
    }
    let sample = |v: &[String]| v.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
    ctx.notes.push(format!("condition overload: {applied} attacks set from {} page rows", rows.len()));
    if !no_weapon.is_empty() {
        ctx.notes.push(format!(
            "condition overload: {} rows name a weapon we do not have (e.g. {})",
            no_weapon.len(),
            sample(&no_weapon)
        ));
    }
    if !unclear.is_empty() {
        ctx.notes.push(format!(
            "condition overload: {} rows match no single attack, left at the default (e.g. {})",
            unclear.len(),
            sample(&unclear)
        ));
    }
    if repeated > 0 {
        ctx.notes.push(format!(
            "condition overload: {repeated} rows matched an attack another row already set; kept the first"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"
==Attack Catalog==
===Primaries===
{| class="wikitable sortable"
|-
!Weapon!!Attack Name!!Projectile Type!!Attack Unmodded Damage!!Actual CO Damage Bonus at +100%!!CO Damage Bonus Relative To Base Damage!!Math/Behavior Type!!Notes
|-
|{{Weapon|Arca Plasmor}}||Normal Attack||Projectile||600||600||100%||Multiplying
|-
|{{Weapon|Braton}}/{{Weapon|Mk1-Braton|Mk1}}||Incarnon Form Radial Attack||AoE||74||70||95%||Adding||Radial hit only receives CO bonus on target directly hit by bullet.
|-
|{{Weapon|Coda Bassocyst}}||Alt-fire||Homing Projectile||303||0||0%||N/A||Does not apply
|}
===Melees===
{| class="wikitable sortable"
!Weapon!!Attack Name!!Attack Damage!!CO Damage Bonus at +100%!!CO Damage Bonus Relative To Base Damage!!Math/Behavior Type!!Notes
|-
|{{Weapon|Tenet Agendus}}
|Heavy Attack Wave 1
|2800
|560
|20%
|Multiplying
|
|}
===Stances===
{| class="wikitable sortable"
! Class !! Stance !! Neutral
|-
| [[Sword]] || {{M|Iron Phoenix}} || 100%
|}
==Patch History==
"#;

    #[test]
    fn parses_rows_by_header() {
        let rows = parse_page(PAGE);
        assert_eq!(rows.len(), 4, "{rows:#?}");
        assert_eq!(rows[0].weapons, ["Arca Plasmor"]);
        assert_eq!(rows[0].bonus.behavior, CoBehavior::Multiplying);
        assert_eq!(rows[0].damage, Some(600.0));
        assert_eq!(rows[1].weapons, ["Braton", "Mk1-Braton"]);
        assert!(rows[1].aoe);
        assert!((rows[1].bonus.ratio - 0.95).abs() < 1e-12);
        assert_eq!(rows[2].bonus.behavior, CoBehavior::None);
        assert_eq!(rows[3].section, "Melees");
        assert_eq!(rows[3].attack, "Heavy Attack Wave 1");
        assert_eq!(rows[3].damage, Some(2800.0));
        assert!((rows[3].bonus.ratio - 0.2).abs() < 1e-12);
    }

    #[test]
    fn cleans_markup() {
        assert_eq!(clean("{{A|Final Verse}} Wordwarden"), "Final Verse Wordwarden");
        assert_eq!(
            clean("Uses {{M|Galvanized Aptitude}} on [[Melee Combo|combo]]"),
            "Uses Galvanized Aptitude on combo"
        );
        assert_eq!(first_percent("100% or 81%"), Some(1.0));
    }

    fn cand(name: &str, index: usize, damage: f64, aoe_child: bool) -> (String, usize, f64, bool) {
        (name.to_string(), index, damage, aoe_child)
    }

    fn pick(row_attack: &str, row_aoe: bool, damage: Option<f64>, ours: &[(String, usize, f64, bool)]) -> Vec<usize> {
        pick_as(row_attack, row_aoe, damage, CoBehavior::Adding, ours)
    }

    fn pick_as(
        row_attack: &str,
        row_aoe: bool,
        damage: Option<f64>,
        behavior: CoBehavior,
        ours: &[(String, usize, f64, bool)],
    ) -> Vec<usize> {
        let row = CoRow {
            section: "Primaries".into(),
            weapons: vec![],
            attack: row_attack.into(),
            aoe: row_aoe,
            damage,
            bonus: CoBonus { behavior, ..CoBonus::default_for(false) },
        };
        let c: Vec<Candidate> = ours
            .iter()
            .map(|(n, i, d, a)| {
                let k = kinds(n);
                Candidate { name: n, index: *i, kinds: Kinds { aoe: k.aoe || *a, ..k }, total_damage: *d }
            })
            .collect();
        match_attack(&row, &c)
    }

    #[test]
    fn matches_differently_named_attacks() {
        let braton = [
            cand("Normal Attack", 0, 24.0, false),
            cand("Incarnon Form", 1, 32.0, false),
            cand("Incarnon Form AoE", 2, 74.0, true),
        ];
        assert_eq!(pick("Incarnon Form Radial Attack", true, Some(74.0), &braton), [2]);
        assert_eq!(pick("Incarnon Mode", false, Some(32.0), &braton), [1]);
        let ambassador =
            [cand("Auto", 0, 29.0, false), cand("Charge", 1, 600.0, false), cand("Charged AoE", 2, 800.0, true)];
        assert_eq!(pick("Alt-fire Hitscan Radial Attack", true, Some(800.0), &ambassador), [2]);
        // Damage differs from ours, but only one attack is an Incarnon one.
        let paris = [
            cand("Uncharged Shot", 0, 160.0, false),
            cand("Charged Shot", 1, 320.0, false),
            cand("Incarnon Form Charged Shot", 2, 460.0, false),
        ];
        assert_eq!(pick("Incarnon Mode", false, Some(520.0), &paris), [2]);
        assert_eq!(pick("Charged Attack", false, Some(320.0), &paris), [1]);
        // Two attacks fit equally: no guess.
        let paracyst = [
            cand("Normal Attack", 0, 33.0, false),
            cand("Harpoon", 1, 15.0, false),
            cand("Harpoon Contact", 2, 15.0, false),
        ];
        assert!(pick("Alt-fire", false, Some(15.0), &paracyst).is_empty());
        // One attack of the listed damage, though the names disagree.
        let vadarya = [cand("Normal Attack", 0, 400.0, false)];
        assert_eq!(pick_as("Primary Fire Lightning Strikes", true, Some(400.0), CoBehavior::None, &vadarya), [0]);
        // "Does not apply" covering two equal attacks.
        let castanas = [cand("Mid-Flight Detonation", 0, 160.0, false), cand("Embedded Detonation", 1, 160.0, true)];
        assert_eq!(pick_as("Normal Attack", true, Some(160.0), CoBehavior::None, &castanas), [0, 1]);
        assert!(pick("Normal Attack", true, Some(160.0), &castanas).is_empty());
    }
}
