//! Companion precepts the fight acts on. Each reads its numbers from the
//! mod's own text (imported) where the text has them, and its timing and the
//! rest from the wiki article named in its rule. Every companion mod has a
//! support level ([`support`]): modelled, partly modelled (what is left out
//! is said), no combat effect, or not modelled yet.

use crate::build::{Buff, BuffKind};
use wf_core::DamageType;

/// Which of the companion weapon's mods a precept's damage takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModUse {
    /// All of them (Vaporize: "affected by the Sentinel's Weapon Mods").
    All,
    /// None (Aerial Prospectus: "not affected by equipped mods").
    None,
    /// Elements, crit and status, not damage (Viral Quills, Acidic Spittle).
    NoDamage,
    /// Base damage only (Trample).
    DamageOnly,
}

/// A precept that deals damage of its own on a cooldown.
#[derive(Debug, Clone, PartialEq)]
pub struct Strike {
    /// Damage per hit before mods and the enemy's defences.
    pub damage: f64,
    pub damage_type: DamageType,
    /// Hits per use: quills, ricochets, shockwaves.
    pub hits: u32,
    /// Seconds between those hits (0: all at once).
    pub every: f64,
    /// Each hit lands on a new enemy (quills, Arc Coil) rather than the
    /// same target.
    pub spread: bool,
    /// Area around the hit enemy (0: that enemy only).
    pub radius: f64,
    /// Enemies within this distance of the player can be picked.
    pub range: f64,
    /// Area around the companion instead of a target (Equilibrium Audit).
    pub around_self: bool,
    pub cooldown: f64,
    /// Seconds from use to the first hit (Aerial Prospectus' beacon).
    pub delay: f64,
    pub crit_chance: f64,
    pub crit_multiplier: f64,
    pub status_chance: f64,
    pub forced: Vec<DamageType>,
    pub mods: ModUse,
    /// Seconds the companion's weapon can't attack after the use.
    pub busy: f64,
    /// The hit enemy can't attack for this long (stun, blind, disarm).
    pub holds: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PreceptEffect {
    /// Every `cooldown` s the companion's next attack deals `mult` × its
    /// damage, strips `strip` of the target's armor (for good), forces
    /// `forced` procs and holds the enemy `holds` s.
    Attack { mult: f64, strip: f64, cooldown: f64, forced: Vec<DamageType>, holds: f64 },
    /// The player's weapon gets `buff` for `duration` s; the next use comes
    /// `cooldown` s after it ends.
    PlayerBuff { buff: Buff, duration: f64, cooldown: f64 },
    /// Flat damage on a cooldown.
    Strike(Strike),
    /// Enemies within `radius` are marked for `duration` s; each mark adds
    /// `bonus` to the companion's damage against them (Fear Sense).
    Mark { bonus: f64, duration: f64, cooldown: f64, radius: f64 },
    /// `count` copies attack with `share` of the companion's damage for
    /// `duration` s, then `cooldown` s pass (Diversified Denial).
    Specters { count: u32, share: f64, duration: f64, cooldown: f64 },
    /// A decoy that draws fire for `duration` s every `cooldown` s, with
    /// `health_share` of the companion's health and `evasion` (Mischief).
    Decoy { duration: f64, cooldown: f64, evasion: f64, health_share: f64 },
    /// Charm: every `cooldown` s a `chance` roll for one buff.
    Charm { chance: f64, cooldown: f64 },
    /// The player heals `share` of max health over `over` s (Medi-Ray).
    Heal { share: f64, over: f64, cooldown: f64 },
    /// The player regains `share` of the companion's max shields, twice
    /// per use (Protect).
    ShieldRestore { share: f64, cooldown: f64 },
    /// Each of the companion's melee hits strips `strip` of the enemy's
    /// armor (Vicious Bond).
    StripOnHit { strip: f64 },
    /// Lets a sentinel's weapon attack enemies within `range` m of the
    /// player (Assault Mode and the per-sentinel attack precepts).
    WeaponAttack { range: f64 },
}

impl PreceptEffect {
    /// The buff the player's weapon gets while the effect is on.
    pub fn player_buff(&self) -> Option<&Buff> {
        match self {
            PreceptEffect::PlayerBuff { buff, .. } => Some(buff),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Precept {
    pub name: String,
    pub effect: PreceptEffect,
    pub rule: &'static str,
    /// What the fight leaves out of the precept, if anything.
    pub partial: Option<&'static str>,
}

/// Sharpened Claws' cooldown: the wiki's Notes (rule precept.sharpened_claws).
pub const SHARPENED_CLAWS_COOLDOWN: f64 = 4.0;
/// Charm's crit outcome: crit chance set to at least 200% for 30 s, one
/// roll in ten; Reinforced Shields: 150 overshields, one in four (Charm
/// article, rule precept.charm).
pub const CHARM_CRIT_FLOOR: f64 = 2.0;
pub const CHARM_CRIT_SECONDS: f64 = 30.0;
pub const CHARM_CRIT_SHARE: f64 = 0.10;
pub const CHARM_SHIELD_SHARE: f64 = 0.25;
pub const CHARM_OVERSHIELD: f64 = 150.0;

/// One number in a mod's text and its unit: '%', 's', 'm', 'x' or ' '.
fn numbers(lines: &[String]) -> Vec<(f64, char)> {
    let mut out = Vec::new();
    for text in lines {
        // Drop <TAGS> from the game's text.
        let mut clean = String::new();
        let mut tag = false;
        for c in text.chars() {
            match c {
                '<' => tag = true,
                '>' => tag = false,
                _ if !tag => clean.push(c),
                _ => {}
            }
        }
        let b = clean.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if b[i].is_ascii_digit() && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) {
                let start = i;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' || b[i] == b',') {
                    i += 1;
                }
                let s: String = clean[start..i].chars().filter(|c| *c != ',').collect();
                let v: f64 = s.trim_end_matches('.').parse().unwrap_or(f64::NAN);
                let word_end = |j: usize| b.get(j).is_none_or(|c| !c.is_ascii_alphabetic());
                let unit = match b.get(i) {
                    Some(b'%') => '%',
                    Some(b's') if word_end(i + 1) => 's',
                    Some(b'm') if word_end(i + 1) => 'm',
                    Some(b'x') if word_end(i + 1) => 'x',
                    _ => ' ',
                };
                out.push((v, unit));
            } else {
                i += 1;
            }
        }
    }
    out
}

struct Nums(Vec<(f64, char)>);

impl Nums {
    fn nth(&self, unit: char, n: usize) -> Option<f64> {
        self.0.iter().filter(|(_, u)| *u == unit).map(|(v, _)| *v).nth(n)
    }
    fn pct(&self, n: usize) -> Option<f64> {
        self.nth('%', n).map(|v| v / 100.0)
    }
    fn secs(&self, n: usize) -> Option<f64> {
        self.nth('s', n)
    }
    fn metres(&self, n: usize) -> Option<f64> {
        self.nth('m', n)
    }
    fn plain(&self, n: usize) -> Option<f64> {
        self.nth(' ', n)
    }
}

fn strike(damage: f64, damage_type: DamageType, range: f64, cooldown: f64) -> Strike {
    Strike {
        damage,
        damage_type,
        hits: 1,
        every: 0.0,
        spread: false,
        radius: 0.0,
        range,
        around_self: false,
        cooldown,
        delay: 0.0,
        crit_chance: 0.0,
        crit_multiplier: 1.0,
        status_chance: 0.0,
        forced: vec![],
        mods: ModUse::None,
        busy: 0.0,
        holds: 0.0,
    }
}

/// The precept a companion mod gives, if the fight models it: the mod's
/// name and its rank's text as imported.
pub fn precept(name: &str, lines: &[String]) -> Option<Precept> {
    let n = Nums(numbers(lines));
    let lower = name.to_ascii_lowercase();
    let (effect, rule, partial): (PreceptEffect, &'static str, Option<&'static str>) = match lower.as_str() {
        "sharpened claws" => {
            // "dealing 300% damage that sunders armor by 120%"
            let (mult, strip) = (n.pct(0)?, n.pct(1)?);
            let e =
                PreceptEffect::Attack { mult, strip, cooldown: SHARPENED_CLAWS_COOLDOWN, forced: vec![], holds: 0.0 };
            (e, "precept.sharpened_claws", None)
        }
        "cat's eye" => {
            // "60% increased critical chance for 10s to allies within 25m every 20s"
            let (cc, duration, cooldown) = (n.pct(0)?, n.secs(0)?, n.secs(1)?);
            let buff = Buff { label: name.to_string(), kind: BuffKind::CritChanceFlat, value: cc };
            (PreceptEffect::PlayerBuff { buff, duration, cooldown }, "precept.cats_eye", None)
        }
        "pounce" => {
            // "dealing 90% Damage and stunning them"; ~8 s cooldown, 3.5 s stun (wiki).
            let e = PreceptEffect::Attack { mult: n.pct(0)?, strip: 0.0, cooldown: 8.0, forced: vec![], holds: 3.5 };
            (e, "precept.pounce", None)
        }
        "draining bite" => {
            // "inflicts 5 stacks of Slash at 150% of its melee damage"; 20 s (wiki).
            let stacks = n.plain(0)? as usize;
            let forced = vec![DamageType::Slash; stacks];
            let e = PreceptEffect::Attack { mult: n.pct(0)?, strip: 0.0, cooldown: 20.0, forced, holds: 0.0 };
            (e, "precept.draining_bite", Some("its self-heal"))
        }
        "fear sense" => {
            // "enemies within 25m. For 25s, its attacks deal +200% damage"; 10 s (wiki).
            let e =
                PreceptEffect::Mark { bonus: n.pct(0)?, duration: n.secs(0)?, cooldown: 10.0, radius: n.metres(0)? };
            (e, "precept.fear_sense", Some("its knockdowns"))
        }
        "charm" => {
            // "40% chance every 27s"
            (PreceptEffect::Charm { chance: n.pct(0)?, cooldown: n.secs(0)? }, "precept.charm", Some(
                "only the critical chance and Reinforced Shields outcomes; energy refund and instant reload are left out",
            ))
        }
        "mischief" => {
            // "invisible for 9s every 7s ... Decoy has a 15% chance to evade"; decoy health 50% (wiki).
            let e = PreceptEffect::Decoy {
                duration: n.secs(0)?,
                cooldown: n.secs(1)?,
                evasion: n.pct(0)?,
                health_share: 0.5,
            };
            (e, "precept.mischief", Some("the decoy's blind on death"))
        }
        "viral quills" => {
            // "Launches 6 quills at enemies within 20m, each dealing 60 Viral Damage ... 4s cooldown."
            // The wiki: 24% crit, 2.2x, 2.2% status (the card's 40% is a bug).
            let mut s = strike(n.plain(1)?, DamageType::Viral, n.metres(0)?, n.secs(0)?);
            s.hits = n.plain(0)? as u32;
            s.spread = true;
            s.crit_chance = 0.24;
            s.crit_multiplier = 2.2;
            s.status_chance = 0.022;
            s.mods = ModUse::NoDamage;
            (PreceptEffect::Strike(s), "precept.viral_quills", Some("the spores its Viral procs grow"))
        }
        "aerial prospectus" => {
            // "within 27m ... 1200 Blast Damage in a 7m radius"; ~2 s delay, ~10 s (wiki).
            let mut s = strike(n.plain(0)?, DamageType::Blast, n.metres(0)?, 10.0);
            s.radius = n.metres(1)?;
            s.delay = 2.0;
            (PreceptEffect::Strike(s), "precept.aerial_prospectus", None)
        }
        "synergized prospectus" => {
            // "nearest enemy in 30m, dealing 300 Electricity Damage in a 10m radius. ... up to 7x"; 10 s (wiki).
            let mut s = strike(n.plain(0)?, DamageType::Electricity, n.metres(0)?, 10.0);
            s.radius = n.metres(1)?;
            s.hits = n.nth('x', 0).unwrap_or(7.0) as u32 + 1;
            s.every = 0.5;
            s.spread = true;
            (PreceptEffect::Strike(s), "precept.synergized_prospectus", Some("the spark's aura ticks between bounces"))
        }
        "focused prospectus" => {
            // "900 Heat Damage over 4.5s"; 5 ticks/s, 100% status, 15 s, the hound braces (wiki).
            let (total, secs) = (n.plain(0)?, n.secs(0)?);
            let ticks = (secs * 5.0).round().max(1.0);
            let mut s = strike(total / ticks, DamageType::Heat, 30.0, 15.0);
            s.hits = ticks as u32;
            s.every = 0.2;
            s.status_chance = 1.0;
            s.busy = secs;
            (PreceptEffect::Strike(s), "precept.focused_prospectus", None)
        }
        "equilibrium audit" => {
            // "knockdown enemies within 15m and deal 300 damage"; three shockwaves, 30 s (wiki).
            let mut s = strike(n.plain(0)?, DamageType::Impact, 0.0, 30.0);
            s.radius = n.metres(0)?;
            s.around_self = true;
            s.hits = 3;
            s.every = 1.0;
            s.busy = 3.0;
            s.holds = 1.0;
            (PreceptEffect::Strike(s), "precept.equilibrium_audit", None)
        }
        "repo audit" => {
            // "disarms enemies within 30m"; 50 Magnetic with a forced proc, 20 s, permanent disarm (wiki).
            let mut s = strike(50.0, DamageType::Magnetic, n.metres(0)?, 20.0);
            s.radius = n.metres(0)?;
            s.around_self = true;
            s.forced = vec![DamageType::Magnetic];
            s.holds = f64::INFINITY;
            (PreceptEffect::Strike(s), "precept.repo_audit", None)
        }
        "diversified denial" => {
            // "Fabricate 3 Specters that fight for 30s. Each deals 85% of the Hound's damage"; 15 s (wiki).
            let e = PreceptEffect::Specters {
                count: n.plain(0)? as u32,
                share: n.pct(0)?,
                duration: n.secs(0)?,
                cooldown: 15.0,
            };
            (e, "precept.diversified_denial", None)
        }
        "vaporize" => {
            // "Every 10s ... 600 damage to an enemy within 30m. Damage dealt affected by Sentinel Weapon Mods."
            // Radiation, no crit or status (wiki).
            let mut s = strike(n.plain(0)?, DamageType::Radiation, n.metres(0)?, n.secs(0)?);
            s.mods = ModUse::All;
            s.holds = 1.0;
            (PreceptEffect::Strike(s), "precept.vaporize", None)
        }
        "arc coil" => {
            // "up to 7 enemies within 10m, dealing 100 Electricity Damage with a 10% Status Chance"; ~1 s (wiki).
            let mut s = strike(n.plain(1)?, DamageType::Electricity, n.metres(0)?, 1.0);
            s.hits = n.plain(0)? as u32;
            s.spread = true;
            s.status_chance = n.pct(0)?;
            (PreceptEffect::Strike(s), "precept.arc_coil", None)
        }
        "proboscis" => {
            // "an enemy within 30m, pulling them back and dealing 100 damage"; ~8 s (wiki).
            let s = strike(n.plain(0)?, DamageType::Impact, n.metres(0)?, 8.0);
            (PreceptEffect::Strike(s), "precept.proboscis", Some("its pull"))
        }
        "trample" => {
            // "dealing 160 Damage to all in its path"; forced Toxin, base damage mods only, ~8 s, 2.5 s dash (wiki).
            let mut s = strike(n.plain(0)?, DamageType::Impact, 20.0, 8.0);
            s.radius = 2.0;
            s.forced = vec![DamageType::Toxin];
            s.mods = ModUse::DamageOnly;
            s.busy = 2.5;
            (PreceptEffect::Strike(s), "precept.trample", Some("its health, armor and damage gain per enemy hit"))
        }
        "acidic spittle" => {
            // "Every 5s spit acidic tar at an enemy within 30m, blinding them for 12s and dealing 120 Corrosive Damage."
            let mut s = strike(n.plain(0)?, DamageType::Corrosive, n.metres(0)?, n.secs(0)?);
            s.holds = n.secs(1)?;
            s.mods = ModUse::NoDamage;
            (PreceptEffect::Strike(s), "precept.acidic_spittle", None)
        }
        "medi-ray" => {
            // "restoring 12% Health over 4s"; 60 s cooldown (wiki).
            (PreceptEffect::Heal { share: n.pct(0)?, over: n.secs(0)?, cooldown: 60.0 }, "precept.medi_ray", None)
        }
        "protect" => {
            // "replenishing both of their shields by 30% of its maximum shields"; every 6 s, 15% twice (wiki).
            (
                PreceptEffect::ShieldRestore { share: n.pct(0)?, cooldown: 6.0 },
                "precept.protect",
                Some("the shield regeneration it lends"),
            )
        }
        "vicious bond" => (
            PreceptEffect::StripOnHit { strip: n.pct(0)? },
            "precept.vicious_bond",
            Some("the spread to enemies near one an ability hit"),
        ),
        "assault mode" | "thumper" | "targeting receptor" | "calculated shot" => {
            (PreceptEffect::WeaponAttack { range: n.metres(0)? }, "companion.weapon_precept", None)
        }
        _ => return None,
    };
    Some(Precept { name: name.to_string(), effect, rule, partial })
}

/// How far the fight models a companion mod.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    /// The fight acts on it ([`precept`] or [`crate::pet`]).
    Modelled,
    /// Out of combat only (loot, scanning, movement).
    NoCombatEffect,
    /// It changes fights, but the engine can't model it yet: why.
    NotModelled(&'static str),
}

/// Companion mods with no effect on a fight against enemies.
const NO_COMBAT: [&str; 30] = [
    "fetch",
    "vacuum",
    "animal instinct",
    "primed animal instinct",
    "loyal retriever",
    "prosperous retriever",
    "resourceful retriever",
    "scavenge",
    "looter",
    "ammo case",
    "investigator",
    "detect vulnerability",
    "botanist",
    "scan matter",
    "dig",
    "retrieve",
    "spare parts",
    "auto omni",
    "security override",
    "tractor beam",
    "anti-grav array",
    "odomedic",
    "energy generator",
    "synth deconstruct",
    "covert bond",
    "stalk",
    "ghost",
    "sanctuary",
    "shelter",
    "mecha recharge",
];

/// Body and recovery mods ([`crate::pet::body`] reads them).
pub const BODY_MODS: [&str; 13] = [
    "link vitality",
    "enhanced vitality",
    "link redirection",
    "calculated redirection",
    "link fiber",
    "metal fiber",
    "medi-pet kit",
    "repair kit",
    "regen",
    "primed regen",
    "tek assault",
    "accelerated deflection",
    "hastened deflection",
];

/// How far the fight models the companion mod `name`.
pub fn support(name: &str, lines: &[String]) -> Support {
    let lower = name.to_ascii_lowercase();
    if precept(name, lines).is_some() || BODY_MODS.contains(&lower.as_str()) {
        return Support::Modelled;
    }
    if NO_COMBAT.contains(&lower.as_str()) {
        return Support::NoCombatEffect;
    }
    Support::NotModelled(match lower.as_str() {
        "null audit" => "copies an Eximus aura and abilities",
        "reflex denial" => "reflects damage the hound takes",
        "evasive denial" => "the hound's dodge",
        "reflect" => "reflects damage the Kavat takes",
        "loyal companion" => "needs the player's damage reduction and a taunt",
        "shield charger" => "changes the player's max shields",
        "guardian" => "restores the player's shields when they run out",
        "medi-ray" | "protect" => "its numbers are missing from the mod text",
        "fatal attraction" => "enemies walk to the sentinel",
        "cordon" => "groups enemies",
        "coolant leak" => "Cold stacks around the companion",
        "stasis field" => "slows projectiles",
        "whiplash mine" | "anti-grav grenade" | "shockwave actuators" | "blast shield" | "hard engage" => "MOA precept",
        "volatile parasite" => "a maggot that draws fire",
        "territorial aggression" | "hunt" | "savagery" | "neutralize" | "howl" | "ferocity" | "unleashed" => {
            "beast precept with no timing data yet"
        }
        "tenacious bond" | "reinforced bond" | "seismic bond" | "astral bond" | "mystic bond" | "momentous bond"
        | "contagious bond" | "duplex bond" | "aerial bond" | "tandem bond" => "bond mod",
        "pack leader" | "primed pack leader" | "hunter recovery" => "heals from the player's hits",
        _ => "not in the engine yet",
    })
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
        assert_eq!(
            s.effect,
            PreceptEffect::Attack { mult: 3.0, strip: 1.2, cooldown: 4.0, forced: vec![], holds: 0.0 }
        );
        let c = m(
            "Charm",
            "Smeeta Kavat has a 40% chance every <LOWER_IS_BETTER>27s to bestow its owner with good fortune.",
        )
        .unwrap();
        assert_eq!(c.effect, PreceptEffect::Charm { chance: 0.4, cooldown: 27.0 });
    }

    #[test]
    fn strikes_read_counts_damage_and_ranges() {
        let q = m(
            "Viral Quills",
            "Launches 6 quills at enemies within 20m, each dealing 60 <DT_VIRAL_COLOR>Viral Damage with 40% Status \
             Chance. If the target is affected by a Viral Status, a Spore is added. 4s cooldown.",
        )
        .unwrap();
        let PreceptEffect::Strike(s) = q.effect else { panic!() };
        assert_eq!((s.hits, s.damage, s.range, s.cooldown, s.status_chance), (6, 60.0, 20.0, 4.0, 0.022));
        let a = m(
            "Aerial Prospectus",
            "Launches a beacon at an enemy within 27m that calls down an Orbital Strike dealing 1200 \
             <DT_EXPLOSION_COLOR>Blast Damage in a 7m radius.",
        )
        .unwrap();
        let PreceptEffect::Strike(s) = a.effect else { panic!() };
        assert_eq!((s.damage, s.range, s.radius, s.damage_type), (1200.0, 27.0, 7.0, DamageType::Blast));
        let d = m(
            "Diversified Denial",
            "Fabricate 3 Specters that fight for 30s. Each deals 85% of the Hound's damage and cannot use Abilities.",
        )
        .unwrap();
        assert_eq!(d.effect, PreceptEffect::Specters { count: 3, share: 0.85, duration: 30.0, cooldown: 15.0 });
        let mi = m(
            "Mischief",
            "Smeeta Kavat becomes invisible for 9s every 7s while a decoy kavat draws fire. Decoy has a 15% chance \
             to evade damage and blinds nearby enemies on death.",
        )
        .unwrap();
        assert_eq!(mi.effect, PreceptEffect::Decoy { duration: 9.0, cooldown: 7.0, evasion: 0.15, health_share: 0.5 });
        let am = m("Assault Mode", "Sentinel will attack the first visible enemy within 30m.").unwrap();
        assert_eq!(am.effect, PreceptEffect::WeaponAttack { range: 30.0 });
    }

    #[test]
    fn every_companion_mod_has_a_support_level() {
        assert_eq!(support("Ammo Case", &[]), Support::NoCombatEffect);
        assert_eq!(support("Link Vitality", &[]), Support::Modelled);
        assert!(matches!(support("Null Audit", &[]), Support::NotModelled(_)));
    }
}
