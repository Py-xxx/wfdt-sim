//! A companion's body in a fight: health, shields and armor from the data
//! (or the hound's and MOA's parts, from the wiki) and its mods, and how it
//! recovers when incapacitated (rules companion.body, companion.immortal).

use serde::Serialize;
use wf_core::{Companion, CompanionKind};

/// Seconds a companion stays incapacitated, and its invulnerability after
/// (Companion article, rule companion.immortal).
pub const RECOVERY: f64 = 60.0;
pub const REVIVE_INVULNERABLE: f64 = 5.0;
/// MOA base stats before parts (MOA (Companion) article, rule companion.body).
pub const MOA_BASE: f64 = 350.0;

/// Hound cores: (name, health, shields, armor) (Hound (Companion) article).
pub const HOUND_CORES: [(&str, f64, f64, f64); 3] =
    [("Adlet", 350.0, 450.0, 350.0), ("Garmr", 350.0, 350.0, 450.0), ("Raiju", 450.0, 350.0, 350.0)];
/// Hound brackets, gilded (doubled): health, shields, armor bonuses.
pub const HOUND_BRACKETS: [(&str, f64, f64, f64); 3] =
    [("Cela", 0.20, 0.30, -0.10), ("Urga", 0.30, -0.10, 0.20), ("Zubb", -0.10, 0.20, 0.30)];
/// A hound without a named core is taken as this one (rule companion.body).
pub const DEFAULT_HOUND_CORE: &str = "Raiju";

/// The player's pools that Link mods share.
#[derive(Debug, Clone, Copy, Default)]
pub struct Owner {
    pub health: f64,
    pub shield: f64,
    pub armor: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Body {
    pub health: f64,
    pub shield: f64,
    pub armor: f64,
    /// Health regenerated per second (Medi-Pet Kit, Repair Kit).
    pub regen: f64,
    /// Shield recharge bonus (Accelerated Deflection), as a fraction.
    pub shield_recharge: f64,
    /// Seconds incapacitated, after recovery mods.
    pub recovery: f64,
    /// Seconds invulnerable after reviving.
    pub revive_invulnerable: f64,
    /// Chance a lethal hit is ignored, and the immunity after (Tek Assault).
    pub cheat_death: f64,
    pub cheat_death_seconds: f64,
    /// Where each number came from.
    pub notes: Vec<String>,
}

/// The first `+N%` (or `N%`) and the first `Ns` in a mod's text.
fn pct_and_secs(lines: &[String]) -> (Option<f64>, Option<f64>, Option<f64>) {
    let text = lines.join(" ");
    let mut pct = None;
    let mut secs = None;
    let mut plain = None;
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) {
            let start = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            let v: f64 = text[start..i].trim_end_matches('.').parse().unwrap_or(0.0);
            match b.get(i) {
                Some(b'%') if pct.is_none() => pct = Some(v / 100.0),
                Some(b's') if secs.is_none() && b.get(i + 1).is_none_or(|c| !c.is_ascii_alphabetic()) => secs = Some(v),
                _ if plain.is_none() => plain = Some(v),
                _ => {}
            }
        } else {
            i += 1;
        }
    }
    (pct, secs, plain)
}

/// The companion's fighting body: `mods` are its companion mods (name and
/// rank text), `owner` the Warframe's pools, `core`/`bracket` a hound's parts.
pub fn body(
    c: &Companion,
    mods: &[(String, Vec<String>)],
    owner: Owner,
    core: Option<&str>,
    bracket: Option<&str>,
) -> Body {
    let mut b = Body { recovery: RECOVERY, revive_invulnerable: REVIVE_INVULNERABLE, ..Body::default() };
    let (mut h, mut s, mut a) =
        (c.health.as_ref().map(|v| v.value), c.shield.as_ref().map(|v| v.value), c.armor.as_ref().map(|v| v.value));
    match c.kind {
        CompanionKind::Hound if h.is_none() => {
            let name = core.unwrap_or(DEFAULT_HOUND_CORE);
            let found = HOUND_CORES.iter().find(|(n, ..)| n.eq_ignore_ascii_case(name));
            let (n, ch, cs, ca) = *found.unwrap_or(&HOUND_CORES[2]);
            if core.is_none() {
                b.notes.push(format!("{}: no \"core\" given; taken as {n}", c.name));
            } else if found.is_none() {
                b.notes.push(format!("{}: unknown core {name:?}; taken as {n}", c.name));
            }
            let (mut fh, mut fs, mut fa) = (1.0, 1.0, 1.0);
            if let Some(br) = bracket {
                match HOUND_BRACKETS.iter().find(|(n, ..)| n.eq_ignore_ascii_case(br)) {
                    Some((_, bh, bs, ba)) => (fh, fs, fa) = (1.0 + bh, 1.0 + bs, 1.0 + ba),
                    None => b.notes.push(format!("{}: unknown bracket {br:?}; none counted", c.name)),
                }
            }
            (h, s, a) = (Some(ch * fh), Some(cs * fs), Some(ca * fa));
        }
        CompanionKind::Moa if h.is_none() => {
            b.notes.push(format!("{}: MOA base 350/350/350; its core and gyro are not read", c.name));
            (h, s, a) = (Some(MOA_BASE), Some(MOA_BASE), Some(MOA_BASE));
        }
        _ => {}
    }
    let (base_h, base_s, base_a) = (h.unwrap_or(0.0), s.unwrap_or(0.0), a.unwrap_or(0.0));
    let (mut add_h, mut add_s, mut add_a) = (0.0, 0.0, 0.0);
    let (mut mul_h, mut mul_s, mut mul_a) = (1.0, 1.0, 1.0);
    for (name, lines) in mods {
        let (pct, secs, plain) = pct_and_secs(lines);
        match name.to_ascii_lowercase().as_str() {
            "link vitality" => add_h += pct.unwrap_or(0.0) * owner.health,
            "link redirection" => add_s += pct.unwrap_or(0.0) * owner.shield,
            "link fiber" => add_a += pct.unwrap_or(0.0) * owner.armor,
            "enhanced vitality" => mul_h += pct.unwrap_or(0.0),
            "calculated redirection" => mul_s += pct.unwrap_or(0.0),
            "metal fiber" => mul_a += pct.unwrap_or(0.0),
            "medi-pet kit" => {
                b.regen += plain.unwrap_or(0.0);
                b.recovery -= secs.unwrap_or(0.0);
            }
            "repair kit" => b.regen += plain.unwrap_or(0.0),
            "regen" | "primed regen" => {
                // "recovery time reduced by 35s. Revives with 10s of invulnerability."
                let all = Nums::of(lines);
                b.recovery -= all.first().copied().unwrap_or(0.0);
                b.revive_invulnerable = b.revive_invulnerable.max(all.get(1).copied().unwrap_or(0.0));
            }
            "tek assault" => {
                b.cheat_death = pct.unwrap_or(0.0);
                b.cheat_death_seconds = secs.unwrap_or(0.0);
            }
            "accelerated deflection" | "hastened deflection" => b.shield_recharge += pct.unwrap_or(0.0),
            _ => {}
        }
    }
    b.health = base_h * mul_h + add_h;
    b.shield = base_s * mul_s + add_s;
    b.armor = base_a * mul_a + add_a;
    b.recovery = b.recovery.max(0.0);
    b
}

/// Every number followed by 's' in the text, in order.
struct Nums;

impl Nums {
    fn of(lines: &[String]) -> Vec<f64> {
        let text = lines.join(" ");
        let b = text.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            if b[i].is_ascii_digit() && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) {
                let start = i;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                    i += 1;
                }
                if b.get(i) == Some(&b's') {
                    out.push(text[start..i].trim_end_matches('.').parse().unwrap_or(0.0));
                }
            } else {
                i += 1;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use wf_core::{ItemId, SourceKind, Sourced};

    /// The constants match the trimmed wiki text kept as fixtures
    /// (Companion oldid 2826089, Hound (Companion) oldid 2833726).
    #[test]
    fn constants_match_the_wiki_fixtures() {
        let comp = include_str!("../../wf-import/tests/fixtures/wiki/Companion (incapacitation).wiki");
        assert!(comp.contains("base duration of 60 seconds") && RECOVERY == 60.0);
        assert!(comp.contains("5 seconds of invulnerability") && REVIVE_INVULNERABLE == 5.0);
        let hound = include_str!("../../wf-import/tests/fixtures/wiki/Hound (Companion) parts.wiki");
        let line = |name: &str| hound.lines().find(|l| l.starts_with(&format!("{name}.png"))).unwrap();
        for (name, h, s, a) in HOUND_CORES {
            let want = format!("{h} Base Health<br/>{s} Base Shields<br/>{a} Base Armor");
            assert!(line(name).contains(&want), "{name}: {}", line(name));
        }
        // Gilded values are the bold ones in brackets: '''(+20%)''' Health.
        for (name, h, s, a) in HOUND_BRACKETS {
            for (x, stat) in [(h, "Health"), (s, "Shields"), (a, "Armor")] {
                let want = format!("'''({:+}%)''' {stat}", (x * 100.0).round() as i64);
                assert!(line(name).contains(&want), "{name}: {want}");
            }
        }
    }

    fn pet(kind: CompanionKind, h: Option<f64>) -> Companion {
        let s = |v: f64| Sourced::new(v, SourceKind::PublicExport);
        Companion {
            id: ItemId::new("/Test/Pet"),
            name: "Pet".into(),
            kind,
            health: h.map(s),
            shield: h.map(|_| s(230.0)),
            armor: h.map(|_| s(300.0)),
            energy: None,
            polarities: vec![],
            compat_tags: vec![],
            claws: None,
            extra: BTreeMap::new(),
        }
    }

    fn m(name: &str, text: &str) -> (String, Vec<String>) {
        (name.into(), vec![text.into()])
    }

    #[test]
    fn link_mods_share_the_owners_pools() {
        let owner = Owner { health: 1000.0, shield: 500.0, armor: 800.0 };
        let mods = [
            m("Link Vitality", "Increase Health by +125% of Warframe's Max Health"),
            m("Link Redirection", "Increase Shield by +125% of Warframe's Max Shield"),
            m("Link Fiber", "Increase Max Armor by +125% of Warframe's Armor"),
            m("Medi-Pet Kit", "+12 Companion Health Regen/s\n-15s Companion Recovery Time"),
        ];
        let b = body(&pet(CompanionKind::Kavat, Some(390.0)), &mods, owner, None, None);
        assert_eq!((b.health, b.shield, b.armor), (390.0 + 1250.0, 230.0 + 625.0, 300.0 + 1000.0));
        assert_eq!((b.regen, b.recovery, b.revive_invulnerable), (12.0, 45.0, 5.0));
    }

    #[test]
    fn hounds_take_their_core_and_bracket() {
        let b = body(&pet(CompanionKind::Hound, None), &[], Owner::default(), Some("Adlet"), Some("Cela"));
        assert!((b.health - 420.0).abs() < 1e-9 && (b.shield - 585.0).abs() < 1e-9 && (b.armor - 315.0).abs() < 1e-9);
        let r = body(
            &pet(CompanionKind::Sentinel, Some(650.0)),
            &[m("Primed Regen", "Sentinel recovery time reduced by 35s. Revives with 10s of invulnerability.")],
            Owner::default(),
            None,
            None,
        );
        assert_eq!((r.recovery, r.revive_invulnerable), (25.0, 10.0));
        let e = body(
            &pet(CompanionKind::Sentinel, Some(650.0)),
            &[m("Enhanced Vitality", "+250% Health")],
            Owner::default(),
            None,
            None,
        );
        assert!((e.health - 650.0 * 3.5).abs() < 1e-9);
    }
}
