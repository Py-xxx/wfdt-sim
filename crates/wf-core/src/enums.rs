//! Closed vocabularies used across the data model. Each one serializes as a
//! plain string and keeps unknown values as `Other(..)`, so a new game term
//! never breaks an import.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Declares a string-backed enum with known variants plus `Other(String)`.
macro_rules! string_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $text:literal),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(into = "String", from = "String")]
        pub enum $name {
            $($variant,)*
            Other(String),
        }

        impl $name {
            pub fn as_str(&self) -> &str {
                match self {
                    $($name::$variant => $text,)*
                    $name::Other(s) => s.as_str(),
                }
            }
        }

        impl From<String> for $name {
            fn from(s: String) -> Self {
                match s.as_str() {
                    $($text => $name::$variant,)*
                    _ => $name::Other(s),
                }
            }
        }

        impl From<$name> for String {
            fn from(v: $name) -> String {
                v.as_str().to_string()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

string_enum!(
    /// Damage types. The first fifteen match the Public Export's
    /// `damagePerShot` array positions 0..=14; higher positions are internal
    /// game types and become `Other("Internal<n>")`.
    DamageType {
        Impact => "Impact",
        Puncture => "Puncture",
        Slash => "Slash",
        Heat => "Heat",
        Cold => "Cold",
        Electricity => "Electricity",
        Toxin => "Toxin",
        Blast => "Blast",
        Radiation => "Radiation",
        Gas => "Gas",
        Magnetic => "Magnetic",
        Viral => "Viral",
        Corrosive => "Corrosive",
        Void => "Void",
        Tau => "Tau",
        True => "True",
        Bind => "Bind",
        Marrow => "Marrow",
        Rend => "Rend",
        Cinematic => "Cinematic",
    }
);

impl DamageType {
    /// Position in the Public Export `damagePerShot` array.
    pub fn from_export_index(i: usize) -> DamageType {
        const ORDER: [DamageType; 15] = [
            DamageType::Impact,
            DamageType::Puncture,
            DamageType::Slash,
            DamageType::Heat,
            DamageType::Cold,
            DamageType::Electricity,
            DamageType::Toxin,
            DamageType::Blast,
            DamageType::Radiation,
            DamageType::Gas,
            DamageType::Magnetic,
            DamageType::Viral,
            DamageType::Corrosive,
            DamageType::Void,
            DamageType::Tau,
        ];
        ORDER.get(i).cloned().unwrap_or_else(|| DamageType::Other(format!("Internal{i}")))
    }

    /// Parses the names used by the wiki and by mod text, including aliases.
    pub fn parse_name(s: &str) -> DamageType {
        match s.trim().to_ascii_lowercase().as_str() {
            "impact" => DamageType::Impact,
            "puncture" => DamageType::Puncture,
            "slash" => DamageType::Slash,
            "heat" | "fire" => DamageType::Heat,
            "cold" | "freeze" => DamageType::Cold,
            "electricity" | "electric" => DamageType::Electricity,
            "toxin" | "poison" => DamageType::Toxin,
            "blast" | "explosion" => DamageType::Blast,
            "radiation" => DamageType::Radiation,
            "gas" => DamageType::Gas,
            "magnetic" => DamageType::Magnetic,
            "viral" => DamageType::Viral,
            "corrosive" => DamageType::Corrosive,
            "void" | "radiant" => DamageType::Void,
            "tau" | "sentient" => DamageType::Tau,
            "true" | "finisher" => DamageType::True,
            "bind" => DamageType::Bind,
            "marrow" => DamageType::Marrow,
            "rend" => DamageType::Rend,
            "cinematic" => DamageType::Cinematic,
            _ => DamageType::Other(s.trim().to_string()),
        }
    }
}

impl DamageType {
    /// Impact, Puncture and Slash.
    pub fn is_physical(&self) -> bool {
        matches!(self, DamageType::Impact | DamageType::Puncture | DamageType::Slash)
    }

    /// Heat, Cold, Electricity and Toxin: the elements that combine.
    pub fn is_primary_element(&self) -> bool {
        matches!(self, DamageType::Heat | DamageType::Cold | DamageType::Electricity | DamageType::Toxin)
    }

    /// Blast, Corrosive, Gas, Magnetic, Radiation and Viral.
    pub fn is_secondary_element(&self) -> bool {
        matches!(
            self,
            DamageType::Blast
                | DamageType::Corrosive
                | DamageType::Gas
                | DamageType::Magnetic
                | DamageType::Radiation
                | DamageType::Viral
        )
    }

    /// The secondary element two different primary elements form.
    pub fn combine(&self, other: &DamageType) -> Option<DamageType> {
        use DamageType::*;
        Some(match (self, other) {
            (Heat, Cold) | (Cold, Heat) => Blast,
            (Electricity, Toxin) | (Toxin, Electricity) => Corrosive,
            (Heat, Toxin) | (Toxin, Heat) => Gas,
            (Cold, Electricity) | (Electricity, Cold) => Magnetic,
            (Heat, Electricity) | (Electricity, Heat) => Radiation,
            (Cold, Toxin) | (Toxin, Cold) => Viral,
            _ => return None,
        })
    }

    /// The type Tau forms with a physical type: Bind, Marrow or Rend.
    pub fn tau_combination(&self) -> Option<DamageType> {
        Some(match self {
            DamageType::Impact => DamageType::Bind,
            DamageType::Puncture => DamageType::Marrow,
            DamageType::Slash => DamageType::Rend,
            _ => return None,
        })
    }
}

string_enum!(
    /// Mod and slot polarities. Public Export codes (`AP_ATTACK`) and wiki
    /// names (`Madurai`) both map here.
    Polarity {
        Madurai => "Madurai",
        Vazarin => "Vazarin",
        Naramon => "Naramon",
        Zenurik => "Zenurik",
        Unairu => "Unairu",
        Penjaga => "Penjaga",
        Umbra => "Umbra",
        Aura => "Aura",
        Universal => "Universal",
        Any => "Any",
    }
);

impl Polarity {
    pub fn parse(s: &str) -> Polarity {
        match s.trim() {
            "AP_ATTACK" | "Madurai" | "V" => Polarity::Madurai,
            "AP_DEFENSE" | "Vazarin" | "D" => Polarity::Vazarin,
            "AP_TACTIC" | "Naramon" | "Bar" | "-" => Polarity::Naramon,
            "AP_POWER" | "Zenurik" | "Ability" => Polarity::Zenurik,
            "AP_WARD" | "Unairu" | "Ward" => Polarity::Unairu,
            "AP_PRECEPT" | "Penjaga" | "Precept" => Polarity::Penjaga,
            "AP_UMBRA" | "Umbra" => Polarity::Umbra,
            "Aura" => Polarity::Aura,
            "AP_UNIVERSAL" | "Universal" | "None" | "" => Polarity::Universal,
            "AP_ANY" | "Any" | "Omni" => Polarity::Any,
            other => Polarity::Other(other.to_string()),
        }
    }
}

string_enum!(
    Rarity {
        Common => "Common",
        Uncommon => "Uncommon",
        Rare => "Rare",
        Legendary => "Legendary",
    }
);

impl Rarity {
    pub fn parse(s: &str) -> Rarity {
        match s.trim().to_ascii_lowercase().as_str() {
            "common" => Rarity::Common,
            "uncommon" => Rarity::Uncommon,
            "rare" => Rarity::Rare,
            "legendary" | "primed" => Rarity::Legendary,
            _ => Rarity::Other(s.trim().to_string()),
        }
    }
}

string_enum!(
    WeaponSlot {
        Primary => "Primary",
        Secondary => "Secondary",
        Melee => "Melee",
        Exalted => "Exalted",
        ArchGun => "ArchGun",
        ArchMelee => "ArchMelee",
        Companion => "Companion",
        Railjack => "Railjack",
        Amp => "Amp",
    }
);

string_enum!(
    /// Trigger types. Wiki text like `Semi-Auto` and export codes like
    /// `SEMI` both normalise here; see [`TriggerType::parse`].
    TriggerType {
        Auto => "Auto",
        Semi => "Semi",
        Burst => "Burst",
        AutoBurst => "AutoBurst",
        MagBurst => "MagBurst",
        Charge => "Charge",
        AutoCharge => "AutoCharge",
        Held => "Held",
        AutoSpool => "AutoSpool",
        Duplex => "Duplex",
        Active => "Active",
        Melee => "Melee",
    }
);

impl TriggerType {
    pub fn parse(s: &str) -> TriggerType {
        let k: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        match k.as_str() {
            "auto" => TriggerType::Auto,
            "semi" | "semiauto" => TriggerType::Semi,
            "burst" => TriggerType::Burst,
            "autoburst" => TriggerType::AutoBurst,
            "magburst" => TriggerType::MagBurst,
            "charge" => TriggerType::Charge,
            "autocharge" | "chargedauto" => TriggerType::AutoCharge,
            "held" => TriggerType::Held,
            "autospool" => TriggerType::AutoSpool,
            "duplex" => TriggerType::Duplex,
            "active" => TriggerType::Active,
            "melee" => TriggerType::Melee,
            _ => TriggerType::Other(s.trim().to_string()),
        }
    }

    /// Wiki weapons with several modes write `Auto / Semi`; returns each mode.
    pub fn parse_modes(s: &str) -> Vec<TriggerType> {
        s.split('/').map(str::trim).filter(|p| !p.is_empty()).map(TriggerType::parse).collect()
    }
}

string_enum!(
    ShotType {
        HitScan => "HitScan",
        Projectile => "Projectile",
        AoE => "AoE",
        DoT => "DoT",
        Thrown => "Thrown",
    }
);

impl ShotType {
    pub fn parse(s: &str) -> ShotType {
        match s.trim().to_ascii_lowercase().replace('-', "").as_str() {
            "hitscan" => ShotType::HitScan,
            "projectile" => ShotType::Projectile,
            "aoe" => ShotType::AoE,
            "dot" => ShotType::DoT,
            "thrown" => ShotType::Thrown,
            _ => ShotType::Other(s.trim().to_string()),
        }
    }
}

/// How a weapon refills its magazine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "style", rename_all = "snake_case")]
pub enum ReloadStyle {
    /// Whole magazine after `reload_time`.
    Normal,
    /// One round at a time.
    ByRound,
    /// Ammo regenerates (Dex Pixia, battery weapons): `rate` rounds per second
    /// after `delay` seconds without firing.
    Regen { rate: Option<f64>, delay: Option<f64> },
    /// Reloads while holstered.
    Holster,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_enums_round_trip_through_json() {
        let v = vec![DamageType::Heat, DamageType::Other("Internal18".into())];
        let s = serde_json::to_string(&v).unwrap();
        assert_eq!(s, r#"["Heat","Internal18"]"#);
        let back: Vec<DamageType> = serde_json::from_str(&s).unwrap();
        assert_eq!(back, v);
    }

    #[test]
    fn trigger_parsing_normalises_both_sources() {
        assert_eq!(TriggerType::parse("SEMI"), TriggerType::Semi);
        assert_eq!(TriggerType::parse("Semi-Auto"), TriggerType::Semi);
        assert_eq!(TriggerType::parse("Auto Burst"), TriggerType::AutoBurst);
        assert_eq!(TriggerType::parse("Auto-Burst"), TriggerType::AutoBurst);
        assert_eq!(TriggerType::parse_modes("Auto / Semi"), vec![TriggerType::Auto, TriggerType::Semi]);
    }

    #[test]
    fn polarity_codes_and_names_agree() {
        assert_eq!(Polarity::parse("AP_ATTACK"), Polarity::parse("Madurai"));
        assert_eq!(Polarity::parse("AP_TACTIC"), Polarity::Naramon);
    }

    #[test]
    fn export_damage_positions() {
        assert_eq!(DamageType::from_export_index(2), DamageType::Slash);
        assert_eq!(DamageType::from_export_index(8), DamageType::Radiation);
        assert_eq!(DamageType::from_export_index(14), DamageType::Tau);
        assert_eq!(DamageType::from_export_index(18), DamageType::Other("Internal18".into()));
    }

    #[test]
    fn combinations() {
        assert_eq!(DamageType::Cold.combine(&DamageType::Toxin), Some(DamageType::Viral));
        assert_eq!(DamageType::Heat.combine(&DamageType::Heat), None);
        assert_eq!(DamageType::Puncture.tau_combination(), Some(DamageType::Marrow));
        assert_eq!(DamageType::parse_name("Rend"), DamageType::Rend);
    }
}
