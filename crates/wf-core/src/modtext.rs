//! Parses the Public Export's mod rank text (`+165% Damage`,
//! `On Kill:\r\n+30% Multishot for 20s. Stacks up to 4x.`) into stats.
//! Lines that carry no number are kept only as raw text; numeric lines with
//! an unknown stat name become `Stat::Unparsed`.

use crate::num::clean_f32_noise;
use crate::{DamageType, Stat, StatMod};
use regex::Regex;
use std::sync::OnceLock;

fn number_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"^(?:((?:Squad|Warframe) receives)\s+)?([+-]\d+(?:\.\d+)?|x\d+(?:\.\d+)?)(%|m\b|s\b)?\s*(?:to\s+)?(.*)$",
        )
        .unwrap()
    })
}

/// `90% chance for +120% Fire Rate ...`
fn chance_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^(\d+(?:\.\d+)?)% chance (?:for|to (?:gain|grant)) (.*)$").unwrap())
}

/// `Increase Critical Chance by 10%. Resets after ...` (Secondary Enervate).
fn increase_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^increase (.+?) by (\d+(?:\.\d+)?)(%?)\.?\s*(.*)$").unwrap())
}

/// `On Hit: Increase ...`: a condition and its effect on one line.
fn inline_condition_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^((?:On|While|When) [^:]{1,60}):\s+(\S.*)$").unwrap())
}

fn color_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<[A-Z_]+_COLOR>|<LINE_SEPARATOR>").unwrap())
}

/// Known stat phrases; matched longest first so `Critical Damage` wins over `Damage`.
/// A stat phrase and the stat it names.
type Phrase = (&'static str, fn() -> Stat);

const PHRASES: &[Phrase] = &[
    ("Heavy Attack Wind Up Speed", || Stat::HeavyAttackWindUp),
    ("Shield Recharge Delay", || Stat::ShieldRechargeDelay),
    ("Weak Point Critical Chance", || Stat::WeakPointCritChance),
    ("Final Status Chance", || Stat::StatusChance),
    ("Headshot Multiplier", || Stat::HeadshotMultiplier),
    ("Slam Attack Damage", || Stat::SlamDamage),
    ("Weak Point Damage", || Stat::WeakPointDamage),
    ("Weakpoint Damage", || Stat::WeakPointDamage),
    ("Shield Recharge", || Stat::ShieldRecharge),
    ("Max Shield Capacity", || Stat::Shield),
    ("Max Health", || Stat::Health),
    ("Health Regen", || Stat::HealthRegen),
    ("Health Regenerated", || Stat::HealthRegen),
    ("Max Energy", || Stat::Energy),
    ("Finisher Damage", || Stat::FinisherDamage),
    ("Status Damage", || Stat::StatusDamage),
    ("Overguard Max", || Stat::Overguard),
    ("Accuracy", || Stat::Accuracy),
    ("Energy Regen", || Stat::EnergyRegen),
    ("Energy", || Stat::Energy),
    ("Heavy Attack Efficiency", || Stat::HeavyAttackEfficiency),
    ("Critical Chance on Weak Points", || Stat::WeakPointCritChance),
    ("Magazine Capacity", || Stat::MagazineCapacity),
    ("Projectile Flight Speed", || Stat::ProjectileSpeed),
    ("Ability Efficiency", || Stat::AbilityEfficiency),
    ("Ability Duration", || Stat::AbilityDuration),
    ("Ability Strength", || Stat::AbilityStrength),
    ("Projectile Speed", || Stat::ProjectileSpeed),
    ("Critical Chance", || Stat::CritChance),
    ("Critical Damage", || Stat::CritDamage),
    ("Status Duration", || Stat::StatusDuration),
    ("Shield Capacity", || Stat::Shield),
    ("Headshot Damage", || Stat::HeadshotDamage),
    ("Combo Duration", || Stat::ComboDuration),
    ("Initial Combo", || Stat::InitialCombo),
    ("Ability Range", || Stat::AbilityRange),
    ("Casting Speed", || Stat::CastingSpeed),
    ("Status Chance", || Stat::StatusChance),
    ("Direct Damage", || Stat::DirectDamage),
    ("Weapon Recoil", || Stat::Recoil),
    ("Punch Through", || Stat::PunchThrough),
    ("Ammo Maximum", || Stat::AmmoMax),
    ("Melee Damage", || Stat::MeleeDamage),
    ("Attack Speed", || Stat::AttackSpeed),
    ("Reload Speed", || Stat::ReloadSpeed),
    ("Sprint Speed", || Stat::SprintSpeed),
    ("Energy Max", || Stat::Energy),
    ("Multishot", || Stat::Multishot),
    ("Fire Rate", || Stat::FireRate),
    ("Ammo Max", || Stat::AmmoMax),
    ("Recoil", || Stat::Recoil),
    ("Health", || Stat::Health),
    ("Shields", || Stat::Shield),
    ("Damage", || Stat::Damage),
    ("Armor", || Stat::Armor),
    ("Range", || Stat::Range),
    ("Zoom", || Stat::Zoom),
];

const ELEMENTS: &[&str] = &[
    "Impact",
    "Puncture",
    "Slash",
    "Heat",
    "Cold",
    "Electricity",
    "Toxin",
    "Blast",
    "Radiation",
    "Gas",
    "Magnetic",
    "Viral",
    "Corrosive",
    "Void",
    "Tau",
];

const FACTIONS: &[&str] = &[
    "Grineer",
    "Corpus",
    "Infested",
    "Corrupted",
    "Orokin",
    "Sentients",
    "Sentient",
    "Murmur",
    "The Murmur",
    "Narmer",
    "Scaldra",
    "Techrot",
];

/// Strips the game's color tags and normalises line endings.
pub fn clean_text(s: &str) -> String {
    color_tag_re().replace_all(s, "").replace("\r\n", "\n").replace('\r', "\n")
}

/// Matches the stat name at the start of `rest`; returns it and the remainder.
fn match_stat(rest: &str) -> (Stat, Option<String>) {
    let lower = rest.to_ascii_lowercase();
    let tail = |n: usize| {
        let t = rest[n..].trim().trim_start_matches(',').trim();
        (!t.is_empty()).then(|| t.to_string())
    };
    // "Damage to Grineer"
    if let Some(after) = lower.strip_prefix("damage to ") {
        for f in FACTIONS {
            if after.starts_with(&f.to_ascii_lowercase()) {
                let name = match *f {
                    "Sentients" => "Sentient",
                    "The Murmur" => "Murmur",
                    other => other,
                }
                .to_string();
                return (Stat::FactionDamage(name), tail("damage to ".len() + f.len()));
            }
        }
    }
    for e in ELEMENTS {
        let el = e.to_ascii_lowercase();
        if lower.starts_with(&format!("{el} resistance")) {
            return (Stat::Resistance(DamageType::parse_name(e)), tail(el.len() + " resistance".len()));
        }
        if lower.starts_with(&el) && lower[el.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric()) {
            return (Stat::Element(DamageType::parse_name(e)), tail(el.len()));
        }
    }
    let mut phrases: Vec<&Phrase> = PHRASES.iter().collect();
    phrases.sort_by_key(|(p, _)| std::cmp::Reverse(p.len()));
    for (phrase, make) in phrases {
        let p = phrase.to_ascii_lowercase();
        if lower.starts_with(&p) && lower[p.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric()) {
            return (make(), tail(p.len()));
        }
    }
    (Stat::Unparsed(rest.trim().to_string()), None)
}

/// Parses one rank's lines into stats.
pub fn parse_rank(lines: &[String]) -> Vec<StatMod> {
    let mut out = Vec::new();
    for raw in lines {
        let text = clean_text(raw);
        let mut condition: Option<String> = None;
        for full in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Some(c) = full.strip_suffix(':') {
                condition = Some(c.trim().to_string());
                continue;
            }
            let mut line = full.to_string();
            if let Some(c) = inline_condition_re().captures(&line.clone()) {
                condition = Some(c[1].to_string());
                line = c[2].to_string();
            }
            let mut chance = None;
            if let Some(c) = chance_re().captures(&line.clone()) {
                chance = c[1].parse::<f64>().ok().map(|v| v / 100.0);
                line = c[2].to_string();
            }
            // "Increase Critical Chance by 10%. Resets after 6 ..." reads as
            // "+10% Critical Chance absolute. Resets after 6 ...".
            if let Some(c) = increase_re().captures(&line.clone()) {
                let rest = c[4].trim();
                line = format!(
                    "+{}{} {}{}",
                    &c[2],
                    &c[3],
                    &c[1],
                    if rest.is_empty() { String::new() } else { format!(" absolute. {rest}") }
                );
            }
            let line = line.as_str();
            let Some(caps) = number_re().captures(line) else {
                continue;
            };
            // `x1.3 Damage to Grineer` is a multiplier: store it as +30%.
            let (n, multiplier) = match caps[2].strip_prefix('x') {
                Some(m) => match m.parse::<f64>() {
                    Ok(v) => ((v - 1.0) * 100.0, true),
                    Err(_) => continue,
                },
                None => match caps[2].parse::<f64>() {
                    Ok(v) => (v, false),
                    Err(_) => continue,
                },
            };
            let unit = caps.get(3).map(|m| m.as_str());
            let percent = multiplier || unit == Some("%");
            let (stat, qualifier) = match_stat(&caps[4]);
            // "Squad receives" (auras) is a condition; "Warframe receives" (Energy Nexus) is the frame itself.
            let squad = caps.get(1).filter(|m| m.as_str().starts_with("Squad")).map(|_| "Squad".to_string());
            out.push(StatMod {
                stat,
                value: clean_f32_noise(if percent { n / 100.0 } else { n }),
                percent,
                condition: squad.or_else(|| condition.clone()),
                qualifier,
                raw: full.to_string(),
                chance,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(s: &str) -> StatMod {
        let v = parse_rank(&[s.to_string()]);
        assert_eq!(v.len(), 1, "{s}: {v:?}");
        v.into_iter().next().unwrap()
    }

    #[test]
    fn plain_percent() {
        let s = one("+165% Damage");
        assert_eq!((s.stat, s.value, s.percent), (Stat::Damage, 1.65, true));
    }

    #[test]
    fn conditional_with_qualifier() {
        let v = parse_rank(&["+110% Multishot".into(), "On Kill:\r\n+30% Multishot for 20s. Stacks up to 4x.".into()]);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].condition, None);
        assert_eq!(v[1].stat, Stat::Multishot);
        assert_eq!(v[1].value, 0.3);
        assert_eq!(v[1].condition.as_deref(), Some("On Kill"));
        assert_eq!(v[1].qualifier.as_deref(), Some("for 20s. Stacks up to 4x."));
    }

    #[test]
    fn elements_resistances_factions_squad() {
        assert_eq!(one("+90% <DT_SLASH_COLOR>Slash").stat, Stat::Element(DamageType::Slash));
        assert_eq!(one("+90% <DT_FIRE_COLOR>Heat").stat, Stat::Element(DamageType::Heat));
        assert_eq!(one("+11% <DT_SENTIENT_COLOR>Tau Resistance").stat, Stat::Resistance(DamageType::Tau));
        assert_eq!(one("+30% Damage to Grineer").stat, Stat::FactionDamage("Grineer".into()));
        let s = one("Squad receives +60% Melee Damage");
        assert_eq!((s.stat, s.condition.as_deref()), (Stat::MeleeDamage, Some("Squad")));
        assert_eq!(one("+60% Critical Damage").stat, Stat::CritDamage);
        let s = one("x1.3 Damage to Grineer");
        assert_eq!((s.stat, s.value, s.percent), (Stat::FactionDamage("Grineer".into()), 0.3, true));
        assert_eq!(one("x1.55 Damage to Sentients").stat, Stat::FactionDamage("Sentient".into()));
    }

    #[test]
    fn units_and_longest_phrase() {
        let s = one("+30m Enemy Radar");
        assert_eq!((s.value, s.percent), (30.0, false));
        assert_eq!(one("+2s Combo Duration").stat, Stat::ComboDuration);
        assert_eq!(one("+100% Energy Max").stat, Stat::Energy);
        assert_eq!(one("Squad receives +0.6 Energy Regen/s").stat, Stat::EnergyRegen);
        let nexus = one("Warframe receives +3 Energy Regen/s");
        assert_eq!((nexus.stat, nexus.value, nexus.condition.as_deref()), (Stat::EnergyRegen, 3.0, None));
        assert_eq!(one("+100% Energy Max").qualifier, None);
        assert_eq!(one("+50% to Headshot Multiplier").stat, Stat::HeadshotMultiplier);
        // Archon Shard and Catalyzing Shields wording.
        let s = one("+225 Armor");
        assert_eq!((s.stat, s.value, s.percent), (Stat::Armor, 225.0, false));
        assert_eq!(one("+225 Max Health").stat, Stat::Health);
        assert_eq!(one("+7.5 Health Regen/s").stat, Stat::HealthRegen);
        let s = one("x0.20 Max Shield Capacity");
        assert_eq!((s.stat, s.percent), (Stat::Shield, true));
        assert!((s.value + 0.8).abs() < 1e-9);
    }

    #[test]
    fn arcane_wording() {
        let v = parse_rank(&[
            "On Critical Hit:\r\n90% chance for +120% Fire Rate to Pistols for 9s\r\n+1 Arcane Revive".into(),
        ]);
        assert_eq!((v[0].stat.clone(), v[0].value, v[0].chance), (Stat::FireRate, 1.2, Some(0.9)));
        assert_eq!(v[0].condition.as_deref(), Some("On Critical Hit"));
        assert_eq!(v[0].qualifier.as_deref(), Some("to Pistols for 9s"));
        let e = one("On Hit: Increase Critical Chance by 10%. Resets after 6 Big Critical Hit.");
        assert_eq!((e.stat, e.value, e.condition.as_deref()), (Stat::CritChance, 0.1, Some("On Hit")));
        assert_eq!(e.qualifier.as_deref(), Some("absolute. Resets after 6 Big Critical Hit."));
        let c =
            parse_rank(&["On <DT_FIRE_COLOR>Heat Status Effect:\r\n+12% Damage for 10s. Stacks up to 480%.".into()]);
        assert_eq!((c[0].stat.clone(), c[0].condition.as_deref()), (Stat::Damage, Some("On Heat Status Effect")));
        // Irradiate has no stat line: nothing to parse.
        assert!(parse_rank(&[
            "On hitting enemies afflicted by 10 stacks of Radiation: Deal 180% of the hit damage to enemies within 7m."
                .into()
        ])
        .is_empty());
    }

    #[test]
    fn unknown_stat_is_kept() {
        assert_eq!(one("+5 Widgets").stat, Stat::Unparsed("Widgets".into()));
        assert!(parse_rank(&["Enhance mods in this set.".into()]).is_empty());
    }
}
