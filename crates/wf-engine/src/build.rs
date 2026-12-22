//! The build format: what Claude (or a test) hands the calculator.
//!
//! ```json
//! { "weapon": "Braton", "attack": 0, "incarnon": false,
//!   "mods": [{"mod": "Serration", "rank": 10},
//!            {"custom": {"name": "Riven", "lines": ["+90% Heat", "+120% Critical Chance"]}}],
//!   "stacks": {"Galvanized Hell": 4},
//!   "buffs": [{"label": "Roar", "kind": "faction", "value": 0.5}],
//!   "ability_strength": null, "combo_multiplier": null }
//! ```

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wf_core::DamageType;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Build {
    /// Weapon name or uniqueName.
    pub weapon: String,
    /// Which attack: its index among the chosen form's attacks, or its name.
    #[serde(default)]
    pub attack: Option<AttackRef>,
    /// Use the Incarnon form's attacks.
    #[serde(default)]
    pub incarnon: bool,
    /// Mods in slot order (top-left to bottom-right); the order decides
    /// which elements combine.
    #[serde(default)]
    pub mods: Vec<BuildMod>,
    /// Active stacks of conditional mod effects, by mod name.
    #[serde(default)]
    pub stacks: BTreeMap<String, f64>,
    #[serde(default)]
    pub buffs: Vec<Buff>,
    /// For ability-scaled weapons (Exalted): 1.0 = 100%.
    #[serde(default)]
    pub ability_strength: Option<f64>,
    /// Run a rule as one of its alternatives, by rule id ("default" forces
    /// the registry's version over one a test adopted). For tests and
    /// sensitivity checks; see `rules::ALTERNATIVES`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub assume: BTreeMap<String, String>,
    /// Melee combo multiplier, for Blood Rush style bonuses.
    #[serde(default)]
    pub combo_multiplier: Option<f64>,
    /// Arcanes: the weapon's own arcane and Warframe arcanes that affect
    /// it (Arcane Velocity). Same format as mods; rank defaults to max.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arcanes: Vec<BuildMod>,
    /// The Warframe: its mods set Ability Strength (unless
    /// `ability_strength` is given) and its abilities' buffs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<crate::frame::FrameBuild>,
    /// Bursts a ramping weapon has fired (Peacemaker). `None`: fully ramped,
    /// as in sustained use. The simulator counts bursts itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramp_bursts: Option<u32>,
    /// A companion that fights alongside: its weapon fires on its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub companion: Option<CompanionBuild>,
    /// The rest of the loadout: weapons carried but not fired, there for
    /// effects that read them (Hunter Synergy reads the primary).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loadout: Option<Loadout>,
    /// Which weapon to hold, in order of preference: the first step whose
    /// conditions hold wins. With a loadout and no rotation the default is
    /// melee when an enemy is in reach, else the first loaded gun (the
    /// fired weapon first).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<Vec<RotationStep>>,
    /// Melee: do a heavy attack whenever the combo count is at least this
    /// (0: every attack). `None`: light attacks only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heavy_at: Option<u32>,
}

/// One step of a rotation: `{"weapon": "melee", "within": 6}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RotationStep {
    /// "main" (the build's own weapon), "primary", "secondary" or "melee".
    pub weapon: String,
    /// Only while an enemy is this close (metres). The player closes the
    /// rest of the way to a melee target (`melee.closing`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<f64>,
    /// Only while it has rounds in its magazine (guns).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loaded: bool,
}

/// Weapons the player carries besides the one fired, each as its own build
/// (weapon, mods, arcanes).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Loadout {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary: Option<Box<Build>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary: Option<Box<Build>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub melee: Option<Box<Build>>,
    /// Carried, never fired here; its arcanes still count (Primary
    /// Dexterity's combo duration works from an arch-gun).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archgun: Option<Box<Build>>,
}

/// `{"name": "Adarza Kavat", "mods": ["Maul", "Bite"]}` or
/// `{"name": "Carrier Prime", "weapon": "Sweeper Prime", "mods": [...]}`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CompanionBuild {
    /// Companion name or uniqueName.
    pub name: String,
    /// The weapon it uses. Beasts default to their claws; robotic
    /// companions (sentinels, MOAs, hounds) must name one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon: Option<String>,
    /// Mods on the companion's weapon, in slot order.
    #[serde(default)]
    pub mods: Vec<BuildMod>,
    /// Companion mods (precepts and stat mods), by name. Precepts with a
    /// script act in the fight; others are listed as not modelled.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub precepts: Vec<BuildMod>,
    /// A hound's core ("Adlet", "Garmr", "Raiju") and bracket ("Cela",
    /// "Urga", "Zubb"), which set its health, shields and armor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bracket: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AttackRef {
    Index(u32),
    Name(String),
}

/// A mod in a build: `"Serration"`, `{"mod": "Serration", "rank": 5}` or
/// `{"custom": {...}}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged, from = "BuildModIn")]
pub enum BuildMod {
    Named {
        #[serde(rename = "mod")]
        name: String,
        /// Defaults to the mod's max rank.
        #[serde(default)]
        rank: Option<u32>,
    },
    Custom {
        custom: CustomMod,
    },
}

#[derive(Deserialize)]
#[serde(untagged)]
enum BuildModIn {
    Plain(String),
    Named {
        #[serde(rename = "mod")]
        name: String,
        #[serde(default)]
        rank: Option<u32>,
    },
    Custom {
        custom: CustomMod,
    },
}

impl From<BuildModIn> for BuildMod {
    fn from(m: BuildModIn) -> Self {
        match m {
            BuildModIn::Plain(name) => BuildMod::Named { name, rank: None },
            BuildModIn::Named { name, rank } => BuildMod::Named { name, rank },
            BuildModIn::Custom { custom } => BuildMod::Custom { custom },
        }
    }
}

impl BuildMod {
    pub fn named(name: &str, rank: Option<u32>) -> Self {
        BuildMod::Named { name: name.to_string(), rank }
    }

    pub fn custom(name: &str, lines: &[&str]) -> Self {
        BuildMod::Custom {
            custom: CustomMod { name: name.to_string(), lines: lines.iter().map(|s| s.to_string()).collect() },
        }
    }
}

/// A mod given as text (a Riven, or a mod at stats the data lacks). The
/// lines use the game's wording and go through the same parser as imported
/// mods: `+90% Heat`, `x1.3 Damage to Grineer`, `On Kill:\n+30% Multishot for 20s. Stacks up to 4x.`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomMod {
    pub name: String,
    pub lines: Vec<String>,
}

/// Something the data layer cannot import yet: an arcane, an ally's
/// ability, a weapon effect. Labelled so results can say what they used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Buff {
    pub label: String,
    #[serde(flatten)]
    pub kind: BuffKind,
    /// A fraction for bonuses (0.5 = +50%), a multiplier for `multiplier`
    /// and `vulnerability` when `as_multiplier` is set, otherwise a fraction.
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BuffKind {
    /// Adds to the base damage bonus, like Serration.
    BaseDamage,
    Multishot,
    CritChance,
    /// Flat critical chance added after relative bonuses (Arcane Avenger).
    CritChanceFlat,
    CritDamage,
    CritDamageFlat,
    StatusChance,
    StatusChanceFlat,
    StatusDamage,
    StatusDuration,
    /// Adds an element (or a physical type bonus) like a mod placed after
    /// all mods.
    Element {
        damage_type: DamageType,
    },
    /// Faction damage against the current target, like Roar.
    Faction,
    /// Weapon-side multiplier on the hit (e.g. Eclipse): value is the bonus,
    /// so 0.3 means ×1.3. Several multiply.
    Multiplier,
    /// Target-side damage vulnerability (e.g. Molecular Prime): value is the
    /// bonus. Buffs sharing a `group` add before multiplying; an optional
    /// damage type limits it to that type.
    Vulnerability {
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        damage_type: Option<DamageType>,
    },
    /// An extra hit like Xata's Whisper: value is the share of the weapon hit.
    ExtraHit {
        damage_type: DamageType,
        /// Only for this kind of weapon: "melee" or "gun" (Toxic Lash's
        /// melee value is twice its gun value).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        only: Option<String>,
        /// Each hit forces a proc of its type, ticking on the extra hit's
        /// damage (Toxic Lash's Toxin).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        forced_proc: bool,
        /// It lands twice on infected enemies, the second time with no proc
        /// (Toxic Lash on Spores).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        infected_twice: bool,
    },
    HeadshotMultiplier,
    WeakPointDamage,
    /// Chance to raise a crit's tier by one (Vigilante pieces give 0.05 each).
    CritTierUp,
    /// Adds to fire rate mods (Mesa's passive gives secondaries +15%).
    FireRate,
    /// Adds to reload speed mods (Penance, Speed).
    ReloadSpeed,
    /// Flat critical chance on head and weak point hits only, after the
    /// body bonus (Covenant's ×4 weak point bonus).
    WeakPointCritChanceFlat,
    /// Multiplies the final critical and status chances (Hall of Mirrors
    /// holograms: their damage share also cuts both chances).
    ChanceMultiplier,
    /// Multiplies the critical damage multiplier (Electric Shield ×2).
    CritDamageMultiplier,
    /// Melee attack speed; nothing for guns (Redline).
    AttackSpeed,
    /// Fire rate for guns only; nothing for melee (Redline).
    GunFireRate,
    /// Flat critical chance after mods, for melee weapons only (Wrathful
    /// Advance's "final critical chance").
    MeleeCritChanceFlat,
    /// Critical chance is at least this after every other bonus (Charm's
    /// "sets critical hit chance to 200% if it's lower").
    CritChanceFloor,
}
