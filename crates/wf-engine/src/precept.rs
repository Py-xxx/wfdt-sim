//! Companion precepts the fight acts on. Each reads its numbers from the
//! mod's own text (imported) and its timing from the wiki article named in
//! its rule. Precepts not listed here are reported as not modelled.

use crate::build::{Buff, BuffKind};

#[derive(Debug, Clone, PartialEq)]
pub enum PreceptEffect {
    /// Every `cooldown` s the companion's next attack deals `mult` × its
    /// damage and strips `strip` of the target's armor (for good).
    Attack { mult: f64, strip: f64, cooldown: f64 },
    /// The player's weapon gets `buff` for `duration` s; the next use comes
    /// `cooldown` s after it ends.
    PlayerBuff { buff: Buff, duration: f64, cooldown: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Precept {
    pub name: String,
    pub effect: PreceptEffect,
    pub rule: &'static str,
}

/// Sharpened Claws' cooldown: the wiki's Notes (rule precept.sharpened_claws).
pub const SHARPENED_CLAWS_COOLDOWN: f64 = 4.0;

/// Numbers in the mod's text, in order: (percentages, seconds).
fn numbers(lines: &[String]) -> (Vec<f64>, Vec<f64>) {
    let mut pct = Vec::new();
    let mut secs = Vec::new();
    for text in lines {
        let clean: String = {
            // Drop <TAGS> from the game's text.
            let mut out = String::new();
            let mut tag = false;
            for c in text.chars() {
                match c {
                    '<' => tag = true,
                    '>' => tag = false,
                    _ if !tag => out.push(c),
                    _ => {}
                }
            }
            out
        };
        let b = clean.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i].is_ascii_digit() && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) {
                let start = i;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                    i += 1;
                }
                let v: f64 = clean[start..i].parse().unwrap_or(f64::NAN);
                match b.get(i) {
                    Some(b'%') => pct.push(v),
                    Some(b's') if b.get(i + 1).is_none_or(|c| !c.is_ascii_alphabetic()) => secs.push(v),
                    _ => {}
                }
            } else {
                i += 1;
            }
        }
    }
    (pct, secs)
}

/// The precept a companion mod gives, if the fight models it: the mod's
/// name and its rank's text as imported.
pub fn precept(name: &str, lines: &[String]) -> Option<Precept> {
    let (pct, secs) = numbers(lines);
    let effect = match name.to_ascii_lowercase().as_str() {
        "sharpened claws" => {
            // "dealing 300% damage that sunders armor by 120%"
            let (mult, strip) = (*pct.first()?, *pct.get(1)?);
            (
                PreceptEffect::Attack { mult: mult / 100.0, strip: strip / 100.0, cooldown: SHARPENED_CLAWS_COOLDOWN },
                "precept.sharpened_claws",
            )
        }
        "cat's eye" => {
            // "60% increased critical chance for 10s to allies within 25m every 20s"
            let (cc, duration, cooldown) = (*pct.first()?, *secs.first()?, *secs.get(1)?);
            (
                PreceptEffect::PlayerBuff {
                    buff: Buff { label: name.to_string(), kind: BuffKind::CritChanceFlat, value: cc / 100.0 },
                    duration,
                    cooldown,
                },
                "precept.cats_eye",
            )
        }
        _ => return None,
    };
    Some(Precept { name: name.to_string(), effect: effect.0, rule: effect.1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(name: &str, text: &str) -> Option<Precept> {
        precept(name, &[text.to_string()])
    }

    #[test]
    fn precepts_read_their_mod_text() {
        let c = m(
            "Cat's Eye",
            "Adarza Kavat grants 60% increased critical chance for 10s to allies within 25m every <LOWER_IS_BETTER>20s.",
        )
        .unwrap();
        match c.effect {
            PreceptEffect::PlayerBuff { buff, duration, cooldown } => {
                assert_eq!((buff.kind, buff.value, duration, cooldown), (BuffKind::CritChanceFlat, 0.6, 10.0, 20.0));
            }
            e => panic!("{e:?}"),
        }
        let s =
            m("Sharpened Claws", "A vicious attack dealing 300% damage that sunders armor by 120% and rends flesh.")
                .unwrap();
        assert_eq!(s.effect, PreceptEffect::Attack { mult: 3.0, strip: 1.2, cooldown: 4.0 });
        assert!(m("Charm", "Smeeta Kavat has a 40% chance every 27s to bestow its owner with good fortune.").is_none());
    }
}
