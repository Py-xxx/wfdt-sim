//! The mechanics registry. Every rule the calculator applies has an entry
//! here with its status and source, and every result lists the rules it
//! used, so an assumption can never pass for a fact.
//!
//! Sources point at the exact wiki revision the rule was read from
//! (`?oldid=`), checked on 2026-12-21. Wiki text is CC BY-SA 3.0.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{LazyLock, RwLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleStatus {
    /// Confirmed by our own in-game measurement.
    Measured,
    /// Stated on the wiki (with a formula or worked example), not yet
    /// measured by us.
    WikiStated,
    /// Our best guess where no source states it. Listed in every result
    /// that depends on it.
    Assumed,
    /// A test contradicted the rule and every alternative we have: the
    /// engine still uses it, and results that depend on it are flagged.
    Contradicted,
}

impl RuleStatus {
    /// Results that depend on a rule with this status are flagged.
    pub fn uncertain(self) -> bool {
        matches!(self, RuleStatus::Assumed | RuleStatus::Contradicted)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Rule {
    pub id: &'static str,
    pub statement: &'static str,
    pub status: RuleStatus,
    pub source: &'static str,
    /// Why the status is what it is, or what would settle an assumption.
    pub note: &'static str,
}

const CALC: &str = "https://wiki.warframe.com/w/Damage/Calculation?oldid=2831612";
const BUFFS_DEFENSE: &str = "https://wiki.warframe.com/w/Buff_%26_Debuff/Buffs/Defense?oldid=2812916";
const PRISMATIC_GEM_ALLIES: &str = "https://wiki.warframe.com/w/Prismatic_Gem?oldid=2821928";
const SPORES: &str = "https://wiki.warframe.com/w/Spores?oldid=2821548";
const TOXIC_LASH: &str = "https://wiki.warframe.com/w/Toxic_Lash?oldid=2833607";
const MIASMA: &str = "https://wiki.warframe.com/w/Miasma?oldid=2821586";
const HALL_OF_MIRRORS: &str = "https://wiki.warframe.com/w/Hall_of_Mirrors?oldid=2836516";
const VEX_ARMOR: &str = "https://wiki.warframe.com/w/Vex_Armor?oldid=2821419";
const COVENANT: &str = "https://wiki.warframe.com/w/Covenant?oldid=2821447";
const WHIPCLAW: &str = "https://wiki.warframe.com/w/Whipclaw?oldid=2821473";
const CONDEMN: &str = "https://wiki.warframe.com/w/Condemn?oldid=2821444";
const DISCHARGE: &str = "https://wiki.warframe.com/w/Discharge?oldid=2821598";
const ECLIPSE: &str = "https://wiki.warframe.com/w/Eclipse?oldid=2821503";
const EFFIGY: &str = "https://wiki.warframe.com/w/Effigy?oldid=2821420";
const ELECTRIC_SHIELD: &str = "https://wiki.warframe.com/w/Electric_Shield?oldid=2823726";
const ELEMENTAL_WARD: &str = "https://wiki.warframe.com/w/Elemental_Ward?oldid=2821418";
const ENSNARE: &str = "https://wiki.warframe.com/w/Ensnare?oldid=2821474";
const GLOOM: &str = "https://wiki.warframe.com/w/Gloom?oldid=2816186";
const PILLAGE: &str = "https://wiki.warframe.com/w/Pillage?oldid=2817402";
const FIRE_BLAST: &str = "https://wiki.warframe.com/w/Fire_Blast?oldid=2821422";
const IMMOLATION: &str = "https://wiki.warframe.com/w/Immolation?oldid=2823544";
const INFERNO: &str = "https://wiki.warframe.com/w/Inferno?oldid=2821423";
const MESMER_SKIN: &str = "https://wiki.warframe.com/w/Mesmer_Skin?oldid=2821544";
const PENANCE: &str = "https://wiki.warframe.com/w/Penance?oldid=2821445";
const RHINO_STOMP: &str = "https://wiki.warframe.com/w/Rhino_Stomp?oldid=2821542";
const TERRIFY: &str = "https://wiki.warframe.com/w/Terrify?oldid=2821497";
const SOUL_PUNCH: &str = "https://wiki.warframe.com/w/Soul_Punch?oldid=2828780";
const MAGNETIZE: &str = "https://wiki.warframe.com/w/Magnetize?oldid=2821494";
const POLARIZE: &str = "https://wiki.warframe.com/w/Polarize?oldid=2821495";
const REDLINE: &str = "https://wiki.warframe.com/w/Redline?oldid=2834310";
const THERMAL_SUNDER: &str = "https://wiki.warframe.com/w/Thermal_Sunder?oldid=2829785";
const KINETIC_PLATING: &str = "https://wiki.warframe.com/w/Kinetic_Plating?oldid=2821439";
const CELESTIAL_TWIN: &str = "https://wiki.warframe.com/w/Celestial_Twin?oldid=2821610";
const DEFY: &str = "https://wiki.warframe.com/w/Defy?oldid=2821612";
const PRIMAL_FURY: &str = "https://wiki.warframe.com/w/Primal_Fury?oldid=2821613";
const WRATHFUL_ADVANCE: &str = "https://wiki.warframe.com/w/Wrathful_Advance?oldid=2821477";
const COLLECTIVE_CURSE: &str = "https://wiki.warframe.com/w/Collective_Curse?oldid=2821479";
const PRISM: &str = "https://wiki.warframe.com/w/Prism?oldid=2821504";
const SHOCK: &str = "https://wiki.warframe.com/w/Shock?oldid=2821594";
const SPECTRAL_SCREAM: &str = "https://wiki.warframe.com/w/Spectral_Scream?oldid=2824228";
const SPEED: &str = "https://wiki.warframe.com/w/Speed?oldid=2821595";
const STRANGLEDOME: &str = "https://wiki.warframe.com/w/Strangledome?oldid=2821476";
const COMPANION: &str = "https://wiki.warframe.com/w/Companion?oldid=2826089";
const SHARPENED_CLAWS: &str = "https://wiki.warframe.com/w/Sharpened_Claws?oldid=2795302";
const HUNTER_SYNERGY: &str = "https://wiki.warframe.com/w/Hunter_Synergy?oldid=2738023";
const CATS_EYE: &str = "https://wiki.warframe.com/w/Cat%27s_Eye?oldid=2793263";
// companions
const HOUND_COMPANION: &str = "https://wiki.warframe.com/w/Hound_(Companion)?oldid=2833726";
const MOA_COMPANION: &str = "https://wiki.warframe.com/w/MOA_(Companion)?oldid=2822726";
const ASSAULT_MODE: &str = "https://wiki.warframe.com/w/Assault_Mode?oldid=2696098";
const VIRAL_QUILLS: &str = "https://wiki.warframe.com/w/Viral_Quills?oldid=2779129";
const AERIAL_PROSPECTUS: &str = "https://wiki.warframe.com/w/Aerial_Prospectus?oldid=2721920";
const SYNERGIZED_PROSPECTUS: &str = "https://wiki.warframe.com/w/Synergized_Prospectus?oldid=2813401";
const FOCUSED_PROSPECTUS: &str = "https://wiki.warframe.com/w/Focused_Prospectus?oldid=2696137";
const EQUILIBRIUM_AUDIT: &str = "https://wiki.warframe.com/w/Equilibrium_Audit?oldid=2696135";
const REPO_AUDIT: &str = "https://wiki.warframe.com/w/Repo_Audit?oldid=2701335";
const DIVERSIFIED_DENIAL: &str = "https://wiki.warframe.com/w/Diversified_Denial?oldid=2696134";
const MISCHIEF: &str = "https://wiki.warframe.com/w/Mischief?oldid=2696205";
const CHARM: &str = "https://wiki.warframe.com/w/Charm?oldid=2719438";
const VAPORIZE: &str = "https://wiki.warframe.com/w/Vaporize?oldid=2824302";
const FEAR_SENSE: &str = "https://wiki.warframe.com/w/Fear_Sense?oldid=2803121";
const POUNCE: &str = "https://wiki.warframe.com/w/Pounce?oldid=2821144";
const DRAINING_BITE: &str = "https://wiki.warframe.com/w/Draining_Bite?oldid=2772210";
const PROBOSCIS: &str = "https://wiki.warframe.com/w/Proboscis?oldid=2821146";
const TRAMPLE: &str = "https://wiki.warframe.com/w/Trample?oldid=2821529";
const MEDI_RAY: &str = "https://wiki.warframe.com/w/Medi-Ray?oldid=2768426";
const PROTECT: &str = "https://wiki.warframe.com/w/Protect?oldid=2835568";
const VICIOUS_BOND: &str = "https://wiki.warframe.com/w/Vicious_Bond?oldid=2696072";
const LINK_VITALITY: &str = "https://wiki.warframe.com/w/Link_Vitality?oldid=2696078";
const ARC_COIL: &str = "https://wiki.warframe.com/w/Arc_Coil?oldid=2804620";
const ACIDIC_SPITTLE: &str = "https://wiki.warframe.com/w/Acidic_Spittle?oldid=2721878";
const TEK_ASSAULT: &str = "https://wiki.warframe.com/w/Tek_Assault?oldid=2775837";
const PRIMED_REGEN: &str = "https://wiki.warframe.com/w/Primed_Regen?oldid=2696100";
const CRIT: &str = "https://wiki.warframe.com/w/Critical_Hit?oldid=2835010";
const STATUS: &str = "https://wiki.warframe.com/w/Status_Effect?oldid=2836471";
const DAMAGE: &str = "https://wiki.warframe.com/w/Damage?oldid=2836454";
const BONUSES: &str = "https://wiki.warframe.com/w/Calculating_Bonuses?oldid=2789463";
const TAU: &str = "https://wiki.warframe.com/w/Damage/Tau_Damage?oldid=2834598";
const OVERVIEW: &str = "https://wiki.warframe.com/w/Damage/Overview_Table?oldid=2828620";
const ARMOR: &str = "https://wiki.warframe.com/w/Armor?oldid=2814011";
const BODY: &str = "https://wiki.warframe.com/w/Enemy_Body_Parts?oldid=2832432";
const FACTION: &str = "https://wiki.warframe.com/w/Faction_Damage_Bonus?oldid=2835002";
const VULN: &str = "https://wiki.warframe.com/w/Damage_Vulnerability?oldid=2833124";
const EXTRA: &str = "https://wiki.warframe.com/w/Extra_Hit?oldid=2819537";
const DOT: &str = "https://wiki.warframe.com/w/Damage_over_Time?oldid=2827345";
const MULTISHOT: &str = "https://wiki.warframe.com/w/Multishot?oldid=2832799";
const SCALING: &str = "https://wiki.warframe.com/w/Enemy_Level_Scaling?oldid=2831429";
const STEEL: &str = "https://wiki.warframe.com/w/The_Steel_Path?oldid=2832660";
const FIRE: &str = "https://wiki.warframe.com/w/Fire_Rate?oldid=2823425";
const RELOAD: &str = "https://wiki.warframe.com/w/Reload?oldid=2825184";
const HEAT: &str = "https://wiki.warframe.com/w/Damage/Heat_Damage?oldid=2825786";
const ELEC: &str = "https://wiki.warframe.com/w/Damage/Electricity_Damage?oldid=2832151";
const GAS: &str = "https://wiki.warframe.com/w/Damage/Gas_Damage?oldid=2827726";
const BLAST: &str = "https://wiki.warframe.com/w/Damage/Blast_Damage?oldid=2827636";
const PUNCH: &str = "https://wiki.warframe.com/w/Punch_Through?oldid=2833624";
const FALLOFF: &str = "https://wiki.warframe.com/w/Damage_Falloff?oldid=2779672";
const OVERGUARD: &str = "https://wiki.warframe.com/w/Overguard?oldid=2826527";
const CO: &str = "https://wiki.warframe.com/w/Condition_Overload_(Mechanic)?oldid=2826494";
const POLARITY: &str = "https://wiki.warframe.com/w/Polarity?oldid=2835634";
const CATALYST: &str = "https://wiki.warframe.com/w/Orokin_Catalyst?oldid=2825405";
const RAZORWING: &str = "https://wiki.warframe.com/w/Razorwing?oldid=2822521";
const PEACEMAKER: &str = "https://wiki.warframe.com/w/Peacemaker?oldid=2821492";
const ENERVATE: &str = "https://wiki.warframe.com/w/Secondary_Enervate?oldid=2822784";
const VELOCITY: &str = "https://wiki.warframe.com/w/Arcane_Velocity?oldid=2807672";
const CASCADIA: &str = "https://wiki.warframe.com/w/Cascadia_Flare?oldid=2827729";
const BIND: &str = "https://wiki.warframe.com/w/Damage/Bind_Damage";
const WARFRAMES: &str = "https://wiki.warframe.com/w/Warframes?oldid=2833086";
const EFFICIENCY: &str = "https://wiki.warframe.com/w/Ability_Efficiency?oldid=2821442";
const UMBRAL: &str = "https://wiki.warframe.com/w/Umbral_Set?oldid=2813624";
const ROAR: &str = "https://wiki.warframe.com/w/Roar?oldid=2834850";
const GALLERY: &str = "https://wiki.warframe.com/w/Shooting_Gallery?oldid=2821490";
const XATA: &str = "https://wiki.warframe.com/w/Xata%27s_Whisper?oldid=2816242";
const NOURISH: &str = "https://wiki.warframe.com/w/Nourish?oldid=2816073";
const MOLECULAR_PRIME: &str = "https://wiki.warframe.com/w/Molecular_Prime?oldid=2832618";
const BREACH_SURGE: &str = "https://wiki.warframe.com/w/Breach_Surge?oldid=2826290";
const RESERVOIRS: &str = "https://wiki.warframe.com/w/Reservoirs?oldid=2821603";
const PRISMATIC_GEM: &str = "https://wiki.warframe.com/w/Prismatic_Gem?oldid=2821928";
const CRYSTALLIZE: &str = "https://wiki.warframe.com/w/Crystallize?oldid=2825559";
const FRACTURED_BLAST: &str = "https://wiki.warframe.com/w/Fractured_Blast?oldid=2815758";
const PICKUPS: &str = "https://wiki.warframe.com/w/Pickups?oldid=2836730";
const EQUILIBRIUM: &str = "https://wiki.warframe.com/w/Equilibrium?oldid=2821745";
const ENERGIZE: &str = "https://wiki.warframe.com/w/Arcane_Energize?oldid=2787392";
const HEALTH_CONVERSION: &str = "https://wiki.warframe.com/w/Health_Conversion?oldid=2832663";
const NULL_STAR: &str = "https://wiki.warframe.com/w/Null_Star?oldid=2821512";
const SHIELD: &str = "https://wiki.warframe.com/w/Shield?oldid=2830756";
const REDUCTION: &str = "https://wiki.warframe.com/w/Damage_Reduction?oldid=2807853";
const PRESERVING_SHELL: &str = "https://wiki.warframe.com/w/Preserving_Shell?oldid=2815759";
const SHATTER_SHIELD: &str = "https://wiki.warframe.com/w/Shatter_Shield?oldid=2821491";
const IRON_SKIN: &str = "https://wiki.warframe.com/w/Iron_Skin?oldid=2831400";
const ENEMIES: &str = "https://wiki.warframe.com/w/Module:Enemies/data?oldid=2830875";
const MELEE_COMBO: &str = "https://wiki.warframe.com/w/Melee_Combo?oldid=2834845";
const MELEE: &str = "https://wiki.warframe.com/w/Melee?oldid=2836826";
const HOLSTER: &str = "https://wiki.warframe.com/w/Holster?oldid=2797787";
const PRIMARY_DEXTERITY: &str = "https://wiki.warframe.com/w/Primary_Dexterity?oldid=2821994";
const VIGOROUS_SWAP: &str = "https://wiki.warframe.com/w/Vigorous_Swap?oldid=2792672";
const FURAX_BODY_COUNT: &str = "https://wiki.warframe.com/w/Amalgam_Furax_Body_Count?oldid=2831726";
// enemy realism
const ACCURACY: &str = "https://wiki.warframe.com/w/Accuracy?oldid=2789449";
const ENEMY_BEHAVIOR: &str = "https://wiki.warframe.com/w/Enemy_Behavior?oldid=2827587";
const LANCER: &str = "https://wiki.warframe.com/w/Lancer?oldid=2798818";
const HEAVY_GUNNER: &str = "https://wiki.warframe.com/w/Heavy_Gunner?oldid=2759560";
const SLASH: &str = "https://wiki.warframe.com/w/Damage/Slash_Damage?oldid=2836355";
const TOXIN: &str = "https://wiki.warframe.com/w/Damage/Toxin_Damage?oldid=2832154";
const MAGNETIC: &str = "https://wiki.warframe.com/w/Damage/Magnetic_Damage?oldid=2821925";
const IMPACT: &str = "https://wiki.warframe.com/w/Damage/Impact_Damage?oldid=2830212";
// ability realism
const ABILITIES: &str = "https://wiki.warframe.com/w/Abilities?oldid=2825540";
const ONE_HANDED: &str = "https://wiki.warframe.com/w/One-Handed_Action?oldid=2744392";
const ENERGY: &str = "https://wiki.warframe.com/w/Energy_Capacity?oldid=2814475";
const SIMULACRUM: &str = "https://wiki.warframe.com/w/Simulacrum?oldid=2821896";
const ARCHON_SHARD: &str = "https://wiki.warframe.com/w/Archon_Shard?oldid=2825218";
const AURA: &str = "https://wiki.warframe.com/w/Aura?oldid=2830230";
const PRECISION_INTENSIFY: &str = "https://wiki.warframe.com/w/Precision_Intensify?oldid=2812990";
const CATALYZING: &str = "https://wiki.warframe.com/w/Catalyzing_Shields?oldid=2823144";
const ADAPTATION: &str = "https://wiki.warframe.com/w/Adaptation?oldid=2833907";
const REACTOR: &str = "https://wiki.warframe.com/w/Orokin_Reactor?oldid=2825406";
const NONE: &str = "";

macro_rules! rule {
    ($id:literal, $status:ident, $source:expr, $statement:literal) => {
        rule!($id, $status, $source, $statement, "")
    };
    ($id:literal, $status:ident, $source:expr, $statement:literal, $note:literal) => {
        Rule { id: $id, statement: $statement, status: RuleStatus::$status, source: $source, note: $note }
    };
}

pub static RULES: &[Rule] = &[
    // Base damage and quantization
    rule!("exalted.razorwing", WikiStated, RAZORWING,
        "Dex Pixia's base damage is multiplied by Ability Strength, so weapon damage mods multiply with Strength."),
    rule!("exalted.peacemaker", WikiStated, PEACEMAKER,
        "Regulators keep a fixed base (50) and add 1.5 × Ability Strength to the base damage bonus, alongside mods like Hornet Strike; each burst of 2 shots adds +7.5% (the first burst included) up to +150% after 20 bursts, multiplying all other bonuses; fire rate ramps from 25% to 100% over 3.5 s of firing and resets after 2 s without a shot.",
        "The damage ramp resets when Peacemaker ends; the simulator starts it fully ramped unless the build gives ramp_bursts."),
    rule!("crit.absolute_bonus", WikiStated, ENERVATE,
        "Secondary Enervate's critical chance is absolute: each stack adds 10 percentage points after relative bonuses."),
    rule!("arcane.enervate", WikiStated, ENERVATE,
        "Secondary Enervate gains a stack per hit (a hitscan shot with multishot counts once, an AoE once) and loses all stacks after N Big Critical Hits (orange or red, tier 2+).",
        "We count Big Critical Hits per pellet; whether several pellets of one shot count once is not stated."),
    rule!("arcane.on_crit", WikiStated, VELOCITY,
        "On Critical Hit arcanes roll their chance once per hit that crits; Arcane Velocity's fire rate adds to fire rate mods."),
    rule!("arcane.on_status", WikiStated, CASCADIA,
        "On <Status> Effect arcanes (Cascadia Flare) gain one stack per hit that applies that status, however many procs the hit makes; each stack has its own timer, up to the cap (40 for Cascadia Flare)."),
    rule!("capacity.polarity", WikiStated, POLARITY,
        "A mod costs its base drain + rank; in a slot of its polarity half that, rounded up; in a slot of another polarity 25% more, rounded up."),
    rule!("capacity.catalyst", WikiStated, CATALYST,
        "A weapon at rank 30 with an Orokin Catalyst has 60 mod capacity."),
    rule!("mods.heavy_triggers", Assumed, NONE,
        "On Heavy Attack Hit effects fire on each enemy a heavy attack hits; On Heavy Attack Kill fires when a heavy attack's own hit kills (not its status ticks afterwards).",
        "The mod texts (Dispatch Overdrive, Exodia Brave) do not say whether status kills after a heavy count."),
    rule!("capacity.reactor", WikiStated, REACTOR,
        "A Warframe or companion at rank 30 with an Orokin Reactor has 60 mod capacity."),
    rule!("capacity.aura", WikiStated, AURA,
        "An aura adds its drain + rank to capacity; twice that in a slot of its polarity, 80% rounded down in a slot of another polarity, as is in a slot without one."),
    rule!("opt.levels", Assumed, NONE,
        "Across levels, a build that falls short of min_survival at a level ranks below one that doesn't (the shortfall summed over levels), then the geometric mean of the objective across levels decides.",
        "A ranking choice, not a game mechanic: one slow level can outweigh two fast ones less than an average would let it."),
    rule!("opt.frame_search", Assumed, NONE,
        "The Warframe search adds mods, arcanes and shards greedily, one at a time, each kept only if it improves the whole loadout's simulation; only mods and arcanes that change the frame's resolved stats are tried, and no augments.",
        "Greedy steps can miss pairs that are only good together; mods whose effects only the fight reads (conditional ones) are not candidates."),
    rule!("opt.polarity_slots", Assumed, NONE,
        "The optimizer treats a weapon's innate polarities as slots it can put any mod in, and counts a Forma for each slot it changes.",
        "The data lists innate polarities without their slot positions, and mod order decides elements; a build may need a Forma more to keep both."),
    rule!("opt.screening", Assumed, NONE,
        "Search screens builds with the hit calculator: health damage per shot × sustained shots per second against the scenario's first enemy, with status stacks estimated as procs per second × 6 s × (1 + status duration), capped at 10, timed mod and arcane effects at full stacks, and reset-on-big-crit arcanes at 5 stacks.",
        "Only decides which builds reach the simulator; the ranking comes from simulating them."),
    rule!("bind.pull", WikiStated, BIND,
        "When an enemy with Bind status dies, other enemies within 5 m + 1 m per Bind stack (15 m at 10) are pulled to its body.",
        "How close to the body they land is not stated; the simulator puts them within 1 m."),
    rule!("frame.flat_after", WikiStated, ARCHON_SHARD,
        "Flat Health, Shield, Energy and Armor bonuses (Archon Shards: +150 or +225 Tauforged) are added after all percentage bonuses; flat Health regeneration (+5 or +7.5/s) too."),
    rule!("frame.squad_aura", WikiStated, AURA,
        "An Aura's effect applies to the whole squad, the player who equips it included (Energy Siphon's +0.6 Energy Regen/s)."),
    rule!("frame.slot_strength", WikiStated, PRECISION_INTENSIFY,
        "Precision Intensify's Ability Strength counts only for the 4th ability slot, a Helminth ability placed there included; it adds to the other Strength bonuses."),
    rule!("frame.catalyzing_shields", WikiStated, CATALYZING,
        "Catalyzing Shields multiplies max shields by 0.8/0.6/0.4/0.2 (ranks 0-3) and makes every shield gate last 0.33/0.67/1.0/1.33 s, however much shield was replenished."),
    rule!("frame.adaptation", WikiStated, ADAPTATION,
        "Adaptation: each hit adds resistance (10% at max rank) to that hit's largest damage type, up to 90% per type; each hit of the type refreshes its 20 s. It multiplies with other reductions and does not protect Overguard; status ticks of a type count as that type."),
    rule!("frame.rank30_stats", WikiStated, WARFRAMES,
        "A rank-30 Warframe has +100 Health, +100 Shields and +50 Energy over its base; Health, Shield and Energy mods multiply the rank-30 value.",
        "Frames with other rank-up bonuses (Nidus and those in the wiki's exception table) are not handled."),
    rule!("frame.umbral_set", WikiStated, UMBRAL,
        "With 2 or 3 Umbral mods equipped, Umbral Intensify's effect grows by 25% / 75%, Umbral Vitality's and Umbral Fiber's by 30% / 80%."),
    rule!("frame.cost_drain", WikiStated, EFFICIENCY,
        "An ability costs base × (2 − Efficiency), kept between 25% and 175% of base; a channelled ability drains base × max((2 − Efficiency) / Duration, 25%) per second."),
    rule!("frame.helminth_values", Assumed, NONE,
        "A subsumed ability uses the Helminth values its article states; values the article does not mention are the same as on the original frame.",
        "Articles state the reduced values in prose; an unmentioned value may still differ in game."),
    rule!("frame.cast_time", Assumed, NONE,
        "A cast whose article states no cast animation takes 1 s, divided by (1 + Casting Speed); the player does not fire while casting unless the ability is one-handed.",
        "Most articles give no cast time (see frame.cast_times for those that do); Simulacrum test 10 times the rest."),
    rule!("frame.recast", Assumed, NONE,
        "A kept-up ability is recast as soon as its effect ends, or 1 s before it ends when recasting refreshes it, if there is energy for it and it would do something now: an effect on enemies needs an enemy within its reach, a weapon buff a living enemy; defensive and placed casts always go.",
        "How a player times recasts; a real player is slower."),
    rule!("frame.recast_charges", Assumed, NULL_STAR,
        "A kept-up ability whose charges (Null Star's particles) are down to half or fewer is recast, which refills them to full.",
        "The wiki says Null Star is recastable (Update 37.0) and that a recast replenishes the particles; when a player recasts is a guess."),
    rule!("frame.precast", Assumed, NONE,
        "Casts with a defensive effect, and placed objects, are cast before the fight starts (energy paid, no cast time), as a player arrives with them up.",
        "A player entering a room cold casts them under fire."),
    rule!("frame.channel", WikiStated, PEACEMAKER,
        "A channelled ability (Peacemaker, Razorwing) stays on until energy runs out or it is turned off; its Exalted weapon is only usable while it is on."),
    rule!("realism.energy_income", Assumed, NONE,
        "A Warframe starts the fight with full energy; energy from outside the fight's own orbs (Zenurik, allies' Energize, a squad) comes in at the realism setting energy_per_s, off by default (casual and good 0; perfect never short), times any active energy multiplier (Nourish). Orbs from kills are simulated (orb.drops).",
        "Set energy_per_s for a squad or Zenurik."),
    rule!("ability.roar", WikiStated, ROAR,
        "Roar adds its bonus as faction damage (additive with Bane mods, used twice for DoTs) for its duration; it cannot be recast while active."),
    rule!("ability.shooting_gallery", WikiStated, GALLERY,
        "Shooting Gallery's damage bonus adds to base damage mods (like Serration) for its duration; it cannot be recast while active."),
    rule!("ability.xatas_whisper", WikiStated, XATA,
        "Xata's Whisper adds an extra Void hit of its bonus × the weapon hit to every damage instance; recasting refreshes it."),
    rule!("ability.nourish", WikiStated, NOURISH,
        "Nourish adds its Viral bonus like a Viral mod placed after the weapon's mods (buffed by Ability Strength); recasting refreshes it."),
    rule!("ability.molecular_prime", WikiStated, MOLECULAR_PRIME,
        "Molecular Prime's wave starts 5 m out and grows 5 m/s for its wave duration; enemies it reaches take +100% damage (×2) for the prime duration and explode on death for Blast damage (×Strength, 60% linear falloff, 20% status) that can chain."),
    rule!("ability.explosion_mods", Assumed, MOLECULAR_PRIME,
        "A death explosion deals the ability's own damage through the enemy's armor and vulnerability, without the killing weapon's mods.",
        "The wiki says the explosion counts as a weapon hit and takes faction damage and some arcanes from the killing weapon; those are left out."),
    rule!("ability.breach_surge", WikiStated, BREACH_SURGE,
        "Enemies blinded by Breach Surge release a spark when damaged (10%) or killed (100%): Radiation damage equal to the damage dealt × the multiplier (×Strength), capped at 5 million, always a 1.5x crit, with 20% (×Strength) status, at another enemy within 10 m. Overguard stops the blind."),
    rule!("ability.spark_chain", Assumed, BREACH_SURGE,
        "Sparks never release sparks, a spark lands at once, and it picks a random enemy within its range.",
        "The wiki only says kills by sparks make no sparks."),
    rule!("ability.reservoirs", WikiStated, RESERVOIRS,
        "A Haste Mote adds fire rate (30% × Strength) and a Shock Mote zaps up to 5 enemies within 15 m (×Range) every 3 s with 10 Electricity (×Strength) and a guaranteed proc."),
    rule!("frame.placed", Assumed, RESERVOIRS,
        "A placed object (a Reservoir) stays for the whole fight and the player keeps its effect, as if standing in range or picking the mote up again.",
        "Holds when the fight happens near the reservoir; a mote lasts 30 s × Duration away from it."),
    rule!("ability.prismatic_gem", WikiStated, PRISMATIC_GEM,
        "While the Prismatic Gem is up, the player gains status chance (100% × Strength, additive to mods) and status duration (100% × Duration); each weapon hit sends a beam at that enemy (at most every 0.4 s) dealing 1000 × Strength each of Heat, Cold, Electricity and Toxin, each with its proc."),
    rule!("ability.gem_aurora", Assumed, PRISMATIC_GEM,
        "The player stands inside the gem's aurora for the whole gem duration.",
        "The gem's beams also fire for hits on enemies inside the aurora from outside it, so only the status bonuses depend on this."),
    rule!("ability.crystallize", WikiStated, CRYSTALLIZE,
        "Hitting a Crystallize growth sets critical chance to 300%, ignoring all other modifiers; hitscan hits also deal twice the critical damage. Enemies are held in place (not with Overguard) and take 500 × Strength Impact on landing."),
    rule!("realism.growth_hits", Assumed, CRYSTALLIZE,
        "Share of shots at a crystallized enemy that hit the growth: perfect 100%, good 80%, casual 50% (realism growth_hit_rate).",
        "Growths are large; the shares are guesses."),
    rule!("ability.fractured_blast", WikiStated, FRACTURED_BLAST,
        "Fractured Blast deals 500 × Strength Impact and Slash (Helminth: 250) to enemies within 14 m (×Range), each hit with its proc."),
    rule!("ability.null_star", WikiStated, NULL_STAR,
        "Null Star's particles attack one enemy within 10 m (×Range) each second for 300 × Strength Blast with a guaranteed proc, one particle per attack."),
    rule!("ability.null_star_defense", WikiStated, NULL_STAR,
        "Each Null Star particle gives 5% (×Strength) damage reduction, at most 90% (75% through the Helminth); a particle leaves with each attack."),
    rule!("ability.preserving_shell", WikiStated, PRESERVING_SHELL,
        "Preserving Shell starts at 40% (×Strength) damage reduction, gains 3% (×Strength) per kill, decays toward its 25% minimum and stops at 90%, for its duration.",
        "The script decays at 1%/s with no delay after kills; the wiki has a 1 s / 2 s delay and 3%/s above 75%."),
    rule!("ability.shatter_shield", WikiStated, SHATTER_SHIELD,
        "Shatter Shield reduces ranged damage by 80% (×Strength), at most 95%, for its duration.",
        "Reflected bullet damage is not simulated."),
    rule!("ability.iron_skin", WikiStated, IRON_SKIN,
        "Iron Skin grants Overguard (1200 × Strength, plus 2.5 × armor) and 3 s of invulnerability on cast."),
    rule!("ability.vitality_mote", WikiStated, RESERVOIRS,
        "A Vitality Mote adds 300 (×Strength) maximum health and heals 30 (×Strength) health per second."),
    rule!("ability.defense", Assumed, NONE,
        "A defensive effect is on from the cast for its seconds (or as long as the cast's other effects); overguard, overshield and invulnerability come once at the cast; healing and reductions apply while on.",
        "Particles leaving and kill gains follow the script's numbers; a Simulacrum damage-taken test would check them."),
    rule!("ability.slow", WikiStated, MOLECULAR_PRIME,
        "Primed enemies are slowed by 50% (×Strength), at most 75%: they move (1 − slow) as fast and their shots, bursts, pauses and reloads take 1 / (1 − slow) as long; Overguard ignores it."),
    rule!("status.cold_slow", WikiStated, STATUS,
        "Cold on an enemy slows its movement, fire rate and attack speed by 50% at one stack, +5% per further stack, 90% at nine; at ten it is frozen, held to a 95% slow here (the 3 s freeze is not stopped outright). Overguard ignores the slow."),
    rule!("ability.slow_stack", Assumed, MOLECULAR_PRIME,
        "Slows multiply: the strongest ability slow and Cold's slow leave (1 − ability) × (1 − Cold) of the enemy's speed, at most a 95% slow.",
        "The Molecular Prime article says its slow stacks with other slows (Snow Globe, Cold) but not how."),
    rule!("ability.recast_wave", Assumed, MOLECULAR_PRIME,
        "A kept-up cast marked recast_wave (Molecular Prime) is cast again while it lasts once at least half the enemies within its reach are without it (a new wave), re-marking everyone in reach.",
        "When a player re-primes is a guess; the article says recasting starts a new wave (at most 5 at once)."),
    rule!("ability.disarm", Assumed, NONE,
        "Enemies blinded (Breach Surge) or held (Crystallize) do not attack while marked.",
        "Blinded enemies stumble and fire wildly in game; some may still hit."),
    rule!("ability.status", Assumed, NONE,
        "An ability's proc ticks like a weapon's on the ability's damage (Slash 35% as true damage, Heat, Toxin, Electricity and Gas 50%; a Blast stack holds 50%) and lasts the normal time times the status duration from active abilities; abilities' procs feed Condition Overload, and Prismatic Gem beams also trigger on-status arcanes.",
        "The wiki gives weapon DoT formulas; abilities are taken to follow them on the ability's damage."),
    rule!("ability.marks_at_cast", Assumed, NONE,
        "An ability that affects enemies in range measures range from the player when the cast lands, with line of sight to every enemy."),
    rule!("damage.ability_strength", Assumed, NONE,
        "Weapons scaled by an ability (Exalted weapons) multiply base damage by Ability Strength before anything else.",
        "Spec step 1. Which weapons scale, and whether all damage types scale equally, needs a Simulacrum check."),
    rule!("damage.base_bonus", WikiStated, BONUSES,
        "Base damage bonuses (Serration, Hornet Strike, +Damage buffs) add together and multiply every damage type."),
    rule!("damage.direct_damage", Assumed, NONE,
        "\"Direct Damage\" (Galvanized mods) adds to the base damage bonus for direct hits only, not for AoE attacks.",
        "Wording of the mods; how it stacks with Serration is not stated."),
    rule!("quantization.types", WikiStated, CALC,
        "Each damage type is rounded to the nearest 1/32 of the attack's modded base damage: sign(x)·floor(|x|·32+0.5)/32, with x = type value / modded base damage."),
    rule!("quantization.combined", WikiStated, CALC,
        "An element formed from several mods and bonuses quantizes its summed value once."),
    rule!("quantization.multipliers_after", WikiStated, CALC,
        "Base damage, faction and other multipliers apply to the quantized values and do not change the rounding."),
    rule!("damage.popup_rounding", WikiStated, CALC,
        "Health damage dealt is rounded to a whole number at the end: floor(raw + 0.5)."),
    // Physical and elemental mods
    rule!("physical.scaling", WikiStated, BONUSES,
        "Impact/Puncture/Slash mods multiply only that type's base damage; with none of that type on the weapon they do nothing."),
    rule!("elements.scaling", WikiStated, BONUSES,
        "Elemental mods add a share of the total base damage as that element."),
    rule!("elements.slot_order", WikiStated, DAMAGE,
        "Primary elements combine in mod slot order (top-left to bottom-right), pairing each uncombined element with the next one; a repeated element joins its first position."),
    rule!("elements.innate_last", WikiStated, DAMAGE,
        "A weapon's innate primary element joins the order last, unless a mod of the same element places it earlier."),
    rule!("elements.innate_two", WikiStated, DAMAGE,
        "With two innate primary elements, the one first in Heat > Cold > Electricity > Toxin goes second to last."),
    rule!("elements.innate_secondary", WikiStated, DAMAGE,
        "Innate secondary elements never combine with modded elements; they stay as they are."),
    rule!("elements.multi_stat_mod", Assumed, DAMAGE,
        "A mod with several element stats places its last-listed element first.",
        "Stated for Riven mods only; applied to every mod with several elements."),
    rule!("elements.buffs_after_mods", Assumed, NONE,
        "Elemental damage from buffs (abilities, arcanes) joins the order after all mods and before innate elements.",
        "The wiki notes this order is undocumented."),
    rule!("tau.combination", WikiStated, TAU,
        "Tau combines with a physical type into Bind (Impact), Marrow (Puncture) or Rend (Slash) only if that physical type was modded and is not zero; the result is the sum of both."),
    rule!("tau.which_physical", Assumed, TAU,
        "Tau pairs with the first modded physical type in slot order.",
        "Generalized from the wiki's one example (Rending Strike, Sensate Strike, Heavy Trauma gives Marrow)."),
    // Crits
    rule!("crit.chance", WikiStated, CRIT,
        "Critical chance = base × (1 + relative bonuses + Blood Rush × (combo − 1)) + flat bonuses."),
    rule!("crit.damage", WikiStated, CRIT,
        "Critical multiplier = quantized base × (1 + relative bonuses) + flat bonuses."),
    rule!("crit.base_quantization", WikiStated, CRIT,
        "The base critical multiplier is clamped to [0, 32] and rounded to a 12-bit step: floor(x·4095/32+0.5)·32/4095, in binary32.",
        "Older worked examples (Nagantaka Prime ×2.3) ignore it; they pass within a stated tolerance."),
    rule!("crit.tiers", WikiStated, CRIT,
        "Crit chance c gives tier floor(c) with probability 1 − frac(c) and tier floor(c)+1 with probability frac(c)."),
    rule!("crit.tier_multiplier", WikiStated, CRIT,
        "A tier-k crit multiplies damage by 1 + k × (critical multiplier − 1)."),
    rule!("crit.headcrit", WikiStated, BODY,
        "A critical headshot on a headcrit body part doubles the critical multiplier: 1 + k × (2 × CM − 1)."),
    rule!("crit.tier_up", WikiStated, CRIT,
        "Vigilante set pieces give a 5% chance each to raise a crit's tier by one."),
    // Multishot
    rule!("multishot.distribution", WikiStated, MULTISHOT,
        "Modded multishot m fires floor(m) pellets plus one more with probability frac(m); each pellet hits, crits and procs on its own."),
    // Faction, multipliers, vulnerability
    rule!("faction.multiplier", WikiStated, FACTION,
        "Faction damage bonuses multiply total damage against that faction (and its Kuva/Amalgam/Deimos variants), not Corrupted or Narmer."),
    rule!("faction.dot_twice", WikiStated, FACTION,
        "Faction bonuses apply again to the DoT of status effects the hit causes."),
    rule!("multiplier.weapon", Assumed, NONE,
        "Weapon-side multipliers (Eclipse-like buffs) multiply the hit after faction and before body part, and count as part of the weapon hit for extra hits and DoT seeds."),
    rule!("vulnerability.multiplicative", WikiStated, VULN,
        "Damage vulnerability multiplies damage taken; separate sources multiply, except listed families which add within their group."),
    rule!("vulnerability.dot", Assumed, VULN,
        "Vulnerability applies once to each DoT tick (as damage the target takes), not to the stored seed.",
        "The wiki says vulnerability does not double-dip but does not say where it applies."),
    rule!("extra_hit.formula", WikiStated, EXTRA,
        "Extra hit = weapon hit damage (with crit and body part) × extra-hit % × (1 + faction), so faction counts twice."),
    // Body parts
    rule!("body.weak_point", WikiStated, BODY,
        "Weak point multiplier = part multiplier + weak point bonuses, with bonuses at 1.5× on a head."),
    rule!("body.headshot_bonus", WikiStated, BODY,
        "Headshot multiplier bonuses multiply a head hit: × (1 + Σ headshot bonuses)."),
    rule!("body.aoe", WikiStated, CALC,
        "AoE damage cannot hit weak points or headshot; the hit is treated as a body hit."),
    rule!("body.default_head", WikiStated, BODY,
        "Heads take 3× by default (1.5× for The Murmur and Techrot); Corpus humanoids cannot be headcrit."),
    // Defenses
    rule!("defense.type_modifier", WikiStated, OVERVIEW,
        "Each faction takes ×1.5 from its weak damage types and ×0.5 from its resisted types (Update 36 table)."),
    rule!("defense.shield_modifier", Assumed, OVERVIEW,
        "Faction damage-type modifiers also apply to shields and Overguard.",
        "Since Update 36 the table is per faction, not per health class; not stated for shields."),
    rule!("defense.armor", WikiStated, ARMOR,
        "Armor multiplies health damage by 1 − 0.9·sqrt(AR/2700), or 1 − AR/(AR+300) above 2700 armor."),
    rule!("defense.armor_min_one", WikiStated, ARMOR,
        "Against armor, each damage type deals at least 1."),
    rule!("defense.armor_ignored", WikiStated, CALC,
        "True damage and Slash bleed (Cinematic) ignore armor."),
    rule!("defense.armor_strip", Assumed, ARMOR,
        "Net armor = armor × (1 − strips of total armor) × (1 − Corrosive strip) × (1 − Heat strip).",
        "The wiki says Heat and Corrosive work on current armor and abilities on total; the combined order is ours."),
    rule!("defense.shields", WikiStated, CALC,
        "Shields are not reduced by armor; Toxin bypasses shields and hits health."),
    rule!("defense.overguard", Assumed, NONE,
        "Overguard takes damage like shields (no armor), including Toxin.",
        "Not read from a source yet."),
    // Status effects on the target
    rule!("status.viral", WikiStated, STATUS,
        "Viral stacks amplify health damage by 100% plus 25% per further stack, up to 325% at 10."),
    rule!("status.magnetic", WikiStated, STATUS,
        "Magnetic stacks amplify shield and Overguard damage by 100% plus 25% per further stack, up to 325% at 10."),
    rule!("status.corrosive", WikiStated, STATUS,
        "Corrosive strips 26% armor plus 6% per further stack, up to 80% at 10."),
    rule!("status.heat", Assumed, STATUS,
        "An active Heat proc strips 50% of current armor.",
        "The wiki says the strip builds up gradually; we use the full 50%."),
    rule!("status.cold", WikiStated, STATUS,
        "Cold stacks add +0.1 critical multiplier, +0.05 per further stack up to +0.5 at 9, +1.0 when frozen at 10; not for AoE."),
    rule!("status.puncture", WikiStated, STATUS,
        "Puncture stacks add 5% flat critical chance each, up to 25%; not for AoE."),
    rule!("status.tau", WikiStated, TAU,
        "Tau stacks multiply the status chance of hits by 1 + 10% per stack, up to +100%; forced procs are unaffected."),
    // Procs and DoT
    rule!("status.chance", WikiStated, STATUS,
        "Status chance = base × (1 + bonuses) + flat bonuses, per pellet; above 100% each pellet procs floor(c) times plus one more with probability frac(c)."),
    rule!("status.distribution", WikiStated, STATUS,
        "A proc's type is drawn in proportion to each damage type's share of the hit."),
    rule!("status.distribution_quantized", Assumed, STATUS,
        "Proc weights use the damage values after 1/32 rounding.",
        "The wiki's example uses unrounded values; a proc-count test in the Simulacrum would settle it."),
    rule!("status.forced", WikiStated, STATUS,
        "Forced procs happen on every hit in addition to rolled procs."),
    rule!("dot.tick", WikiStated, CALC,
        "DoT tick = max(1, (1 + seed) × C) × M in binary32, with C = 0.35 (Slash) or 0.5 (Heat, Electricity, Toxin, Gas), seed = the hit's modded base damage with Status Damage, and M = element bonus × (1 + faction).",
        "Older worked examples (Gas page) omit the +1 start; they pass within a stated tolerance."),
    rule!("dot.seed", WikiStated, DOT,
        "The DoT seed includes base damage bonuses, faction, critical multiplier, body part multipliers and Status Damage, but not physical or elemental mods."),
    rule!("dot.element_bonus", WikiStated, CALC,
        "Heat, Electricity and Toxin ticks scale with (1 + that element's mod bonus) even when it combined; Gas only with literal Gas bonuses; Slash with none."),
    rule!("dot.ticks", WikiStated, DOT,
        "Ticks = floor(tick rate × (duration − first tick delay)) + 1; status DoTs last 6 s × (1 + Status Duration) and tick once per second."),
    rule!("dot.first_tick", Assumed, DOT,
        "Status DoTs tick first after 1 s, so 6 s gives 6 ticks.",
        "Derived from the wiki's \"Bleed ticks 6 times over 6 seconds\"."),
    rule!("dot.slash_cinematic", WikiStated, CALC,
        "Slash bleed deals Cinematic damage: no armor, no faction type modifier."),
    rule!("blast.stacks", WikiStated, CALC,
        "Each Blast stack expires after 1.5 s for max(1, 0.3 × H); at 10 stacks (4 on bosses) it detonates for 3 × ΣH to other enemies within 5 m."),
    // Mods
    rule!("mods.conditional", Assumed, NONE,
        "Conditional mod stats (On Kill, On Headshot, timed) count only with the stacks they have: given by the build in the calculator, earned by events in the simulator.",
        "See mods.sim_triggers for how the simulator earns them."),
    rule!("co.sources_additive", WikiStated, CO,
        "Condition Overload-type bonuses (Condition Overload, Galvanized Aptitude/Shot/Savvy, ...) add together, then apply as one bonus by the attack's behaviour."),
    rule!("co.listed", WikiStated, CO,
        "This attack's Condition Overload behaviour and base come from the wiki's per-attack catalog (imported, with the page revision as source)."),
    rule!("co.default", WikiStated, CO,
        "Attacks the catalog does not list: direct hits add the bonus at 100% of base damage; explosions and other AoE get none."),
    rule!("co.adding", WikiStated, CO,
        "Adding: base × [(1 + damage bonuses) × other multipliers + bonus × ratio]. The bonus part leaves out final multipliers (Eclipse-like) and range falloff."),
    rule!("co.multiplying", WikiStated, CO,
        "Multiplying: base × (1 + damage bonuses) × (1 + bonus × ratio) × other multipliers."),
    rule!("co.ratio", WikiStated, CO,
        "The bonus is based on the damage the catalog gives for the attack, as a fraction of its base (charged bows use uncharged damage: 50%; child bombs use the parent's)."),
    rule!("co.direct_target", WikiStated, CO,
        "Explosions and clouds that get the bonus give it only to the enemy the shot hit directly; beam AoE gives it to every enemy it touches."),
    rule!("co.dots", Assumed, CO,
        "Status DoTs scale from the hit with the Condition Overload bonus in it, for both behaviours.",
        "The catalog notes Tysis as not affecting its DoT, implying the norm for Adding attacks; not stated for Multiplying ones."),
    rule!("co.wording", Assumed, NONE,
        "A mod stat worded \"+X% Damage per Status Type affecting the target\" counts as a Condition Overload-type bonus even when the wiki page does not list the mod (e.g. Cull the Weak)."),
    rule!("co.variants", Assumed, CO,
        "A catalog row measured on one variant (e.g. Braton Prime) applies its ratio to every weapon the row names.",
        "The page lists one set of values per row."),
    rule!("mods.per_status_type", WikiStated, STATUS,
        "\"Per Status Type\" bonuses (Galvanized mods) multiply by the number of different status effects on the target."),
    // ---- Milestone 3: combat simulator ---------------------------------
    // Enemies
    rule!("enemy.scaling_curves", WikiStated, SCALING,
        "Health, shields and armor multiply base values by 1 + g(q), q = level − base level, g = C·q^E in binary32; two curves blend by smoothstep over q = 70..80 (faction coefficients).",
        "The page gives no worked examples; values are checked against its formulas only."),
    rule!("enemy.armor_cap", WikiStated, SCALING,
        "Level-scaled armor is capped at 2700; armor below 200 starts at 200 (strips can still take it lower)."),
    rule!("enemy.eximus_base", WikiStated, SCALING,
        "Eximus units get a level-dependent base health and shield increase before scaling."),
    rule!("enemy.overguard", WikiStated, OVERGUARD,
        "Eximus base Overguard is 12, scaled by 1 + 0.0015q⁴ blended into 1 + 260q^0.9 over q = 45..50, q = level − 1."),
    rule!("enemy.steel_path", WikiStated, STEEL,
        "Steel Path multiplies enemy health and shields by 2.5 and leaves armor alone; the +100 levels are part of the scenario level."),
    rule!("enemy.damage_scaling", WikiStated, SCALING,
        "Enemy attack damage = base × (1 + 0.015q^1.55), q = level − base level; Corpus, Grineer and Techrot use 1 + 0.015q^1.75 blended by smoothstep into 1 + 0.0075q^1.55 and deal ×2; Infested deal ×3. Steel Path adds no damage multiplier of its own.",
        "We read the page's 1–25 blend range as level difference q, like the stat curves."),
    rule!("enemy.faction_fallback", Assumed, SCALING,
        "Factions the scaling page does not name (Narmer, Stalker, Fornax Drowners, Sump Dazannah, Duviri and other groups) use the Grineer stat curves and the plain damage curve with no faction multiplier.",
        "The page lists only Grineer, Scaldra, Corpus, Infested, Anarchs, Corrupted, Murmur, Sentient, Unaffiliated and Techrot."),
    rule!("enemy.attack_data", WikiStated, ENEMIES,
        "An enemy's attacks (damage per type at its base level, status chance, multishot) and weapon names come from the wiki's enemy data modules."),
    rule!("enemy.fire_timing", Assumed, NONE,
        "A ranged enemy fires its first listed attack at its weapon's fire rate, magazine and reload as the player version lists them (1 shot per second, no reload when the weapon is unknown); burst counts are ignored; it starts 1 s after spawning at a random point in its first interval.",
        "Enemy AI pauses, takes cover and bursts; a Simulacrum timing of shots taken per minute would replace this."),
    rule!("enemy.melee_timing", Assumed, NONE,
        "A melee enemy swings its melee attack once a second while within 2.5 m of the player.",
        "Swing speed differs by unit and is not in the data."),
    rule!("enemy.no_status", Assumed, NONE,
        "Enemy status effects on the player (Slash and Toxin ticks, Magnetic, Corrosive armor loss) are not simulated; only the direct damage of each hit.",
        "Status damage on the player can be large at high levels; results are optimistic there."),
    rule!("player.armor", WikiStated, ARMOR,
        "Armor reduces damage to health by armor / (armor + 300); it does not protect shields."),
    rule!("player.shields", WikiStated, SHIELD,
        "Warframe shields take 50% of damage; Toxin skips shields; overshields (up to 1200) are taken before shields and do not regenerate."),
    rule!("player.shield_recharge", WikiStated, SHIELD,
        "Shields recharge at (15 + 5% of max) per second, starting 1 s after a hit, or 4 s after the last hit taken while gated."),
    rule!("player.shield_gate", WikiStated, SHIELD,
        "When a hit empties the shields, nothing leaks to health and the player is invulnerable for Shield/180 + 1/3 s below 53 shields, (Shield/350)^0.65 + 1/3 s up to 1150, 2.5 s above.",
        "The page says the window scales with max shields replenished since the last gate; we put the shields replenished since then into the formula."),
    rule!("player.damage_reduction", WikiStated, REDUCTION,
        "Damage reductions multiply together and with armor, and apply to shields and health but not to Overguard."),
    rule!("player.overguard", Assumed, NONE,
        "Overguard takes all damage first with no reduction; damage past the Overguard on the hit that breaks it is lost.",
        "Whether the excess carries to shields is not stated on the pages we read."),
    rule!("enemy.fire_share", Assumed, NONE,
        "Each enemy shoots at the player for a share of every 4 s (casual 60%, good 40%, perfect 25%: realism enemy_fire_share), at a random point in the cycle, and holds fire the rest: line of sight, cover and AI pauses together.",
        "No source gives enemy engagement time; a Simulacrum count of shots taken per minute would set it."),
    rule!("realism.incoming_hits", Assumed, NONE,
        "Share of enemy shots and swings that hit the player: casual 50%, good 30%, perfect 15% (realism incoming_hit_rate); the player is in every enemy's line of fire.",
        "Covers dodging, cover and enemy inaccuracy together; a Simulacrum damage-taken run would calibrate it."),
    rule!("enemy.movement", Assumed, NONE,
        "Melee units run at 6 m/s to 2 m from the player; other units walk at 4 m/s to 12 m and stop.",
        "Placeholder speeds until behaviour archetypes are measured."),
    // enemy realism ------------------------------------------------------
    // Enemy AI fire, movement and pulls, and enemy status effects on the
    // player (crates/wf-sim/src/fight/enemy_ai.rs, movement.rs).
    rule!("enemy.weapon_stats", Assumed, ENEMIES,
        "An enemy's gun uses the player version's fire rate, magazine, reload and spool as the weapon data lists them; with no weapon in the data it fires once a second with no reload.",
        "Enemy weapon versions may differ from the player's; a Simulacrum count of shots in a burst and the time between bursts would settle it."),
    rule!("enemy.burst_fire", Assumed, LANCER,
        "Ranged enemies other than heavies fire in bursts: the attack's BurstCount where the enemy data lists one, else 5 shots (the Elite Lancer's listed count), at the weapon's fire rate, then pause 1-2 s (uniform) before the next burst.",
        "The Lancer page says Lancers mostly fire in bursts; it gives no counts or pauses."),
    rule!("enemy.heavy_sustained", Assumed, HEAVY_GUNNER,
        "Heavy units (type Heavy) keep firing until the magazine is empty, spooling up like the player weapon (timing.spool), then reload; they never take cover.",
        "The Heavy Gunner page describes suppressing fire that peaks after spooling and advises attacking while she reloads; the Enemy Behavior page says heavy units do not hide."),
    rule!("enemy.cover_after_reload", Assumed, ENEMY_BEHAVIOR,
        "After reloading, a non-heavy ranged enemy takes cover with 50% chance for 2-4 s (uniform): it neither fires nor moves.",
        "The Enemy Behavior page says units that run dry are more likely to strafe, back off or take cover; the chance and time are guesses."),
    rule!("enemy.acquire", Assumed, ACCURACY,
        "An enemy's first attack comes 1-1.5 s (uniform) after it spawns; its hit chance starts at 50% of its aim curve and rises linearly to the full curve over 2 s from its first shot.",
        "The Accuracy page says enemies need time to reach full aim once aware of the player; the times are guesses."),
    rule!("enemy.aim_graph", Assumed, ACCURACY,
        "Each ranged shot (each pellet) hits with a chance that depends on range and weapon type (piecewise linear), scaled by 0.1: before the scale, rifle 80% at 0 m, 70% at 10, 45% at 25, 25% at 50; heavy 70/60/40/20%; pistol 90% at 0, 75% at 8, 40% at 20, 15% at 40; shotgun 90% at 0, 70% at 5, 35% at 12, 10% at 25; sniper 30% at 0, 50% at 10, 80% at 30, 60% at 60. A Lancer at 15 m lands about 5% of its shots on a good player.",
        "The Accuracy page (a section marked conjecture) says each enemy weapon has an AimGraph of hit chance by range, pistols best up close and snipers best at range; the graphs are images with no values and the page gives no hit rate. The 0.1 scale follows the user's play (most enemy shots miss) until the Lancer fire test measures it; the \"high\" reading drops the scale."),
    rule!("enemy.player_movement", Assumed, ACCURACY,
        "Ranged hit chance is multiplied by 1 - 0.5 x realism player_movement (share of time the player sprints, slides, jumps or wall-runs): casual 20%, good 40%, perfect 60%.",
        "Update 15.5 on the Accuracy page: player movement lowers enemy accuracy, more the faster the player moves; the size is a guess."),
    rule!("enemy.melee_hits", Assumed, NONE,
        "A melee swing within reach (2.5 m) hits 80% of the time, once a second.",
        "Swing speed and how often a swing whiffs are not in the data."),
    rule!("realism.ai_modifiers", Assumed, NONE,
        "With the enemy AI on, realism incoming_hit_rate multiplies the AI's hit chance and enemy_fire_share is the chance each burst goes ahead (otherwise the enemy holds for a burst and a pause); both are 1 in every preset.",
        "Kept as knobs for calibration against Simulacrum time-to-down runs."),
    rule!("enemy.ai_movement", Assumed, ENEMY_BEHAVIOR,
        "Every 0.5 s each enemy picks a course: melee units run at 6 m/s to 2 m from the player; gunners walk at 4 m/s into a range band (rifle 10-20 m, heavy 8-15, pistol 6-15, shotgun 4-10, sniper 25-40) and hold there; units push apart to keep 1.5 m between them; slows cut movement speed like attack speed.",
        "The page says melee units rush and gunners use cover and avoid other enemies while pathing; speeds and bands are guesses."),
    rule!("ability.slow_movement", WikiStated, MOLECULAR_PRIME,
        "A slow (Molecular Prime's) slows enemy movement as well as their attacks."),
    rule!("ability.pull", Assumed, NONE,
        "A pull (Ensnare, Magnetize, Strangledome) moves enemies in a straight line at the script's pull speed until they are within its gather distance of the anchor (the marked enemy nearest the player, or the player); units with Overguard are not pulled.",
        "The ability pages give pull ranges but not pull speeds."),
    rule!("player_status.procs", WikiStated, STATUS,
        "Each enemy pellet that lands procs at its attack's status chance, the type drawn in proportion to its damage types; a player carries at most one stack of each type, so a new proc refreshes it; Overguard grants status immunity."),
    rule!("player_status.blocked_no_proc", Assumed, NONE,
        "Hits stopped by invulnerability, a shield gate or a blocking charge proc nothing.",
        "The pages do not say whether a blocked hit can still proc."),
    rule!("player_status.dot_ticks", Assumed, DOT,
        "Player damage-over-time procs tick once a second for 6 s, the first tick 1 s after the proc, on the hit's total damage at the enemy's level.",
        "Taken from how enemy procs tick."),
    rule!("player_status.slash", WikiStated, STATUS,
        "Slash on the player: bleed for 10% of the hit's damage per second for 6 s, past armor."),
    rule!("player_status.slash_shields", WikiStated, SLASH,
        "Bleed does not bypass shields: its ticks hit shields first."),
    rule!("player_status.toxin", WikiStated, TOXIN,
        "Toxin on the player: 50% of the hit's damage per second as Toxin for 6 s; Toxin skips player shields but not Overguard."),
    rule!("player_status.heat_dot", Assumed, STATUS,
        "Heat on the player: 50% of the hit's damage per second as Heat for 6 s.",
        "The page says 50% base Heat damage over 6 seconds for players; we read it as per second, as for enemies."),
    rule!("player_status.heat_strip", WikiStated, HEAT,
        "Heat strips the player's armor by 15.9%, 29.3%, 40.5% then 50% over 2 s and gives it back over 6 s once the proc ends."),
    rule!("player_status.gas", WikiStated, STATUS,
        "Gas on the player: 50% of the hit's damage per second as Gas for 6 s."),
    rule!("player_status.corrosive", WikiStated, STATUS,
        "Corrosive on the player: armor -26% for 8 s."),
    rule!("player_status.strips_add", Assumed, NONE,
        "Heat and Corrosive armor losses on the player add together.",
        "Not stated for players."),
    rule!("player_status.viral", WikiStated, STATUS,
        "Viral on the player: damage to health x2 for 6 s."),
    rule!("player_status.magnetic", Assumed, MAGNETIC,
        "Magnetic on the player: damage to shields x2, no shield recharge, and 30 energy drained at once and each second, for 3 s.",
        "The Magnetic page says 3 s and 90 energy in all since a patch; the Status Effect page says 4 s and 20 energy a second."),
    rule!("player_status.no_effect", WikiStated, IMPACT,
        "Impact procs do nothing to players (no stagger); Electricity on the player only hurts allies within 3 m (Status Effect page)."),
    rule!("player_status.puncture", Assumed, STATUS,
        "Puncture on the player: everything the player deals is cut by 30% (x0.7) for 10 s; a new proc refreshes it.",
        "The Status Effect page says \"reduces any damage dealt to 30%\"; read as by 30%, the way the enemy line words it (\"by 40%\"). The alternative \"literal\" reads it as x0.3."),
    rule!("player_status.cold", WikiStated, STATUS,
        "Cold on the player: fire rate and attack speed -10% per stack, up to 4 stacks, each lasting 6 s on its own (movement slow not simulated)."),
    rule!("player_status.radiation", Assumed, STATUS,
        "Radiation on the player: gun shots hit half as often for 4 s (melee unaffected); solo, the ally-damage part does nothing.",
        "The page says it reduces firing accuracy but gives no amount; 50% is a guess."),
    rule!("player_status.not_simulated", Assumed, STATUS,
        "Blast procs on the player (the Status Effect page lists no player effect for Blast) and procs with no stated player effect (Bind, Marrow, Rend, Void, Tau) are counted but do nothing.",
        "Some sources describe a knockdown from Blast on players; the page does not."),
    // Weapon timing
    rule!("timing.fire_rate", WikiStated, FIRE,
        "Modded fire rate = base × (1 + fire rate bonus); shots are 1 / fire rate apart."),
    rule!("timing.charge", WikiStated, FIRE,
        "Charge time = base / (1 + fire rate bonus), at most 10× base; a charged shot takes charge time + 1 / fire rate."),
    rule!("timing.burst", WikiStated, CALC,
        "A burst fires its shots burst-delay apart, then waits 1 / fire rate before the next burst."),
    rule!("timing.burst_delay_unmodded", Assumed, NONE,
        "Fire rate bonuses do not change the delay between shots inside a burst.",
        "The wiki formula leaves it unstated; measure with a burst weapon and a fire rate mod."),
    rule!("timing.reload", WikiStated, RELOAD,
        "Reload time = base reload time / (1 + reload speed bonus)."),
    rule!("timing.reload_delay", WikiStated, RELOAD,
        "Firing a magazine empty waits 1 / fire rate before reloading unless the player reloads by hand; battery weapons always wait."),
    rule!("timing.battery", WikiStated, RELOAD,
        "Battery weapons recharge after delay / (1 + reload speed) (at least 0.5 s), at their recharge rate per second."),
    rule!("timing.magazine_rounding", Assumed, NONE,
        "Modded magazine capacity rounds to the nearest whole round.",
        "Check a magazine mod giving a fractional result in the arsenal."),
    rule!("timing.ammo_cost", WikiStated, CALC,
        "Shots per magazine = magazine / ammo cost per shot."),
    rule!("timing.spool", Assumed, NONE,
        "Spool-up weapons ramp linearly from 50% to full fire rate over their spool shot count; reloading resets the spool.",
        "The wiki lists spool shot counts but not the starting rate."),
    rule!("timing.incarnon", Assumed, NONE,
        "Incarnon form starts fully charged, fires its charges and reverts; each normal-form hit adds the weapon's charge gain; transforming takes 1 s.",
        "Charge gain conditions differ per weapon (some need headshots)."),
    rule!("timing.ammo_pickup", Assumed, NONE,
        "Each kill drops an ammo pickup with the preset's chance, giving the weapon's pickup amount.",
        "Real drop tables vary by enemy and mission."),
    // Status in time
    rule!("status.over_100", WikiStated, STATUS,
        "Each pellet applies floor(SC) procs plus one more with chance frac(SC); each proc's type is drawn independently by weight."),
    rule!("status.durations", WikiStated, STATUS,
        "Durations: Slash, Heat, Toxin, Electricity, Gas, Viral, Magnetic, Cold, Impact 6 s; Puncture 10 s; Corrosive and Tau 8 s; Radiation 12 s; Blast fuse 1.5 s; all × (1 + status duration)."),
    rule!("status.stack_caps", WikiStated, STATUS,
        "Stacking statuses cap at 10 (Puncture and Impact at 5); a stack past the cap replaces the oldest."),
    rule!("status.own_timers", WikiStated, DOT,
        "Every DoT and stacking proc has its own timer (Heat excepted)."),
    rule!("heat.combined", WikiStated, HEAT,
        "Heat stacks share one tick per second; a new Heat proc adds its damage and refreshes every stack's duration."),
    rule!("heat.new_stack_next_tick", Assumed, NONE,
        "A new Heat stack's damage is included from the group's next tick.",
        "Measure tick sizes right after adding a stack."),
    rule!("heat.armor_ramp", WikiStated, HEAT,
        "Heat strips armor every 0.5 s × (1 + status duration) by a factor 0.5^¼, reaching 50% after 4 steps; after it ends, armor returns in 4 steps of 1.5 s (50 / 40.5 / 29.3 / 15.9 / 0%)."),
    rule!("electricity.chain", WikiStated, ELEC,
        "Each Electricity tick hits every enemy within 3 m of the afflicted target, the target included."),
    rule!("electricity.stops_on_death", Assumed, NONE,
        "Electricity procs stop ticking when their host dies.",
        "Unlike Gas, the wiki does not say the chain outlives the host."),
    rule!("gas.cloud", WikiStated, GAS,
        "A Gas cloud ticks on every enemy within 3 m (+0.3 m per further stack, 6 m at 10) and keeps ticking after its host dies."),
    rule!("gas.cloud_position", Assumed, NONE,
        "A Gas cloud follows its host while alive and stays where the host died."),
    rule!("blast.fuse", WikiStated, BLAST,
        "Each Blast stack deals max(1, 0.3H) to its host after 1.5 s × (1 + status duration); at the stack cap all stacks go off at once."),
    rule!("blast.radial", WikiStated, BLAST,
        "At the stack cap or on the host's death, stacks detonate for 3H each on other enemies within 5 m, without falloff; the host takes only the single-target part."),
    rule!("aoe.falloff", WikiStated, FALLOFF,
        "Damage falls linearly from 100% at the falloff start to (1 − reduction) at its end."),
    rule!("aoe.falloff_status", Assumed, NONE,
        "Falloff scales a hit's status damage the same as its direct damage."),
    rule!("punch_through.bodies", Assumed, PUNCH,
        "Each enemy body a shot passes through uses 0.55 m of punch through.",
        "Fitted to the wiki example: 1.2 m passes two Butchers, 2.1 m passes three."),
    rule!("sim.aoe_parent_inferred", Assumed, NONE,
        "An AoE attack the wiki data does not link to another attack follows the one its name extends (\"Incarnon Form AoE\" after \"Incarnon Form\"; a bare \"Radial Attack\" after the shot listed before it), going off where that shot lands.",
        "The wiki's AttackParentIndex is missing on these attacks; melee and standalone AoE (no area word in the name) stay unlinked."),
    rule!("sim.hit_radius", Assumed, NONE,
        "Enemies are 0.5 m wide for shot lines and AoE reach."),
    rule!("sim.targeting", Assumed, NONE,
        "The player shoots the nearest living enemy."),
    rule!("defense.shield_overflow", Assumed, NONE,
        "When a hit breaks shields, the unused share of the hit carries to health; Overguard overflow is lost.",
        "Measure on a shielded unit."),
    rule!("overguard.status", WikiStated, OVERGUARD,
        "Enemies with Overguard still take status effects (only crowd control is ignored); Cold stacks cap at 4 while Overguard lasts.",
        "Not modelled yet: the Electricity proc Magnetic stacks force when Overguard breaks."),
    rule!("sim.no_regen", Assumed, NONE,
        "Enemy shields and Overguard do not regenerate during a fight (Milestone 3)."),
    rule!("realism.presets", Assumed, NONE,
        "Player presets: casual / good / perfect accuracy, headshot rate, retarget delay and downtime are estimates.",
        "To be tuned from Simulacrum recordings (calibration)."),
    rule!("realism.accuracy_range", Assumed, NONE,
        "Hit chance is the preset accuracy up to 15 m, then falls as 15 / distance."),
    rule!("mods.sim_triggers", Assumed, NONE,
        "On Kill, On Hit, On Headshot, On Weak Point, On Reload, On Critical Hit and On <Status> Effect stacks are gained by those events, each stack with its own timer; When Aiming is on while firing; other triggers use the build's fixed stacks.",
        "Some mods refresh all stacks instead; measure Galvanized mods."),
    rule!("defense.evasion", Assumed, BUFFS_DEFENSE,
        "Evasion (Razorwing's 50%) makes that share of enemy shots miss; several sources multiply the chance to be hit; melee attacks are not evaded.",
        "The wiki says only that shots \"suffer from heavy inaccuracy, often missing\"; measure hits taken in Razorwing."),
    // Companions
    // companions
    rule!("companion.immortal", WikiStated, COMPANION,
        "Companions do not die: at zero health they are Incapacitated for 60 s (less with Regen, Primed Regen, Medi-Pet Kit), neither attack nor use precepts meanwhile, then revive at full health and shields with 5 s of invulnerability (10 s with Regen)."),
    rule!("companion.body", WikiStated, HOUND_COMPANION,
        "A companion's health, shields and armor are the export's (rank 30 values since Update 34); a hound's come from its core (Adlet 350/450/350, Garmr 350/350/450, Raiju 450/350/350) times its gilded bracket. Companion shields take full damage (no 50% like Warframes'), armor reduces health damage, and shields gate like the player's.",
        "A hound without \"core\" is taken as Raiju with no bracket."),
    rule!("companion.moa_body", WikiStated, MOA_COMPANION,
        "A MOA's health, shields and armor are 350 each before its parts.",
        "Its core and gyro bonuses are not read."),
    rule!("companion.link_mods", WikiStated, LINK_VITALITY,
        "Link Vitality, Link Redirection and Link Fiber add their share (125% at max rank) of the Warframe's max health, shields and armor; Enhanced Vitality, Calculated Redirection and Metal Fiber multiply the companion's base."),
    rule!("companion.recovery_mods", WikiStated, PRIMED_REGEN,
        "Regen and Primed Regen cut the 60 s incapacitation by 20 s and 35 s and give 10 s of invulnerability on revival; Medi-Pet Kit cuts 15 s and heals 12 health a second, Repair Kit heals 18."),
    rule!("companion.shield_recharge", Assumed, NONE,
        "Companion shields recharge like the player's (15 + 5% of max per second, 1 s after a hit, 4 s after a gate); Medi-Pet Kit and Repair Kit add their health per second.",
        "The wiki gives no companion shield recharge rate."),
    rule!("companion.aggro", Assumed, NONE,
        "While the companion is up, each enemy attack goes to it instead of the player 20% of the time (none while it is incapacitated or hidden by Mischief).",
        "Enemies do shoot companions; how often is not on the wiki. Count hits on the companion vs the player in the Simulacrum."),
    rule!("companion.decoy_aggro", Assumed, NONE,
        "While Mischief's decoy is out, it draws 50% of enemy attacks; it has half the Smeeta's health and shields, evades its share of hits, and the Smeeta is hidden and invulnerable until the decoy dies or its time ends.",
        "The wiki says only that the decoy \"draws fire\"."),
    rule!("companion.attack_rate", Assumed, NONE,
        "While on a target, the companion attacks at its weapon's fire rate (attack speed for claws) 70% of the time; a weapon with a magazine reloads like the player's. Getting to a new target is rule companion.retarget.",
        "A guess until a Simulacrum test counts the companion's hits per 10 s on one frozen target."),
    rule!("companion.retarget", Assumed, NONE,
        "When its target dies the companion takes 0.5 s to pick the next one; a beast or hound then runs at 10 m/s until within 2.5 m. Robotic weapons only need line of sight.",
        "No wiki value for companion movement or target switching; count attacks per 10 s with 3 enemies, AI on, against the frozen-target count."),
    rule!("companion.targets", Assumed, NONE,
        "The companion attacks the enemy nearest the player, keeps it until it dies, and hits the body."),
    rule!("companion.weapon_precept", WikiStated, ASSAULT_MODE,
        "A sentinel's weapon attacks only with Assault Mode (or its own attack precept: Thumper, Targeting Receptor, Calculated Shot), and only enemies within the precept's range of the player (Assault Mode 30 m)."),
    rule!("companion.no_player_triggers", Assumed, NONE,
        "Companion hits do not trigger the player's mods and arcanes (On Hit, On Critical Hit, On <Status> Effect); the statuses they apply still count toward the player's Condition Overload-type bonuses.",
        "The wiki does not say whether arcanes like Cascadia Flare count companion procs."),
    rule!("companion.no_frame_buffs", Assumed, NONE,
        "The Warframe's buffs on weapons (Roar, Eclipse, strength-scaled bonuses) do not reach the companion's weapon; effects on enemies (armor strip, vulnerability, statuses) do.",
        "Some buffs, Roar among them, say they affect allies; companions may count."),
    rule!("precept.timing", Assumed, NONE,
        "Each precept goes off as soon as its cooldown ends and an enemy is in its range, alongside the companion's attacks; only precepts that lock the companion (Focused Prospectus, Equilibrium Audit, Trample) stop its weapon meanwhile. Cooldowns the wiki gives as \"~\" are taken as stated.",
        "The wiki's precept priority order (slot order) is not modelled; with several precepts ready at once all go off."),
    rule!("precept.unstated", Assumed, NONE,
        "Where a precept's wiki article gives no damage type the hit is Impact, no status chance means none, and no crit chance means none; Synergized Prospectus bounces every 0.5 s, Equilibrium Audit's three shockwaves are 1 s apart; an enemy stunned, blinded or disarmed by a precept does not attack meanwhile (like ability.disarm).",
        "Each is a reading of an article that leaves the number out."),
    rule!("precept.sharpened_claws", WikiStated, SHARPENED_CLAWS,
        "Sharpened Claws: every 4 s the Kavat's attack deals its mod's damage multiplier (300% at max rank, multiplying all other bonuses) and strips its armor percentage (120%) of that enemy's armor, once per enemy, for good."),
    rule!("precept.cats_eye", WikiStated, CATS_EYE,
        "Cat's Eye adds its critical chance (60 percentage points at max rank) after other bonuses for its duration (10 s) when an enemy is within 25 m; the cooldown (20 s) starts when the buff ends.",
        ""),
    rule!("precept.player_only", Assumed, NONE,
        "Precept buffs for allies reach the player's weapon; the companion's own weapon is not counted among the allies.",
        "Whether Cat's Eye raises the Kavat's own critical chance is not stated."),
    rule!("precept.charm", WikiStated, CHARM,
        "Charm rolls its chance (40% at max rank) every 27 s; a success gives one of six buffs: critical chance set to at least 200% for 30 s (10%), energy refund (20%), triple affinity (10%), instant reload (25%), Reinforced Shields: the next hit negated and 150 overshields (25%), a rare resource (10%). The fight models the critical chance and Reinforced Shields outcomes."),
    rule!("precept.mischief", WikiStated, MISCHIEF,
        "Mischief: for 9 s every 7 s (max rank) a decoy with 50% of the Smeeta's health and 15% evasion draws fire while the Smeeta is invisible and invulnerable; both end if the decoy dies.",
        "Whether the 7 s counts from the start or the end of the decoy is not stated; the fight counts from the end."),
    rule!("precept.viral_quills", WikiStated, VIRAL_QUILLS,
        "Viral Quills: every 4 s, 6 quills of 60 Viral at enemies within 20 m, 24% crit, 2.2x, 2.2% status (the card's 40% is a bug); the claws' crit, elemental and status mods apply, damage mods do not.",
        "The spores Viral procs grow are not modelled."),
    rule!("precept.aerial_prospectus", WikiStated, AERIAL_PROSPECTUS,
        "Aerial Prospectus: every ~10 s a beacon at an enemy within 27 m calls an orbital strike ~2 s later, 1200 Blast in 7 m, not affected by mods."),
    rule!("precept.synergized_prospectus", WikiStated, SYNERGIZED_PROSPECTUS,
        "Synergized Prospectus: every 10 s a spark seeks the nearest enemy within 30 m and explodes for 300 Electricity in 10 m, ricocheting 7 times to the nearest enemy."),
    rule!("precept.focused_prospectus", WikiStated, FOCUSED_PROSPECTUS,
        "Focused Prospectus: every 15 s a beam of 900 Heat over 4.5 s (5 ticks a second, 100% status) while the hound braces.",
        "The article's notes give 180 per tick, which disagrees with its table's 900 total; the table is used."),
    rule!("precept.equilibrium_audit", WikiStated, EQUILIBRIUM_AUDIT,
        "Equilibrium Audit: every 30 s three shockwaves of 300 damage knock down enemies within 15 m while the hound is locked in place."),
    rule!("precept.repo_audit", WikiStated, REPO_AUDIT,
        "Repo Audit: every 20 s a 30 m pulse deals 50 Magnetic with a forced proc and disarms the enemies it hits for good."),
    rule!("precept.diversified_denial", WikiStated, DIVERSIFIED_DENIAL,
        "Diversified Denial: 3 specters each deal 85% of the hound's damage for 30 s, then 15 s of cooldown; the hound is replaced by them meanwhile."),
    rule!("precept.vaporize", WikiStated, VAPORIZE,
        "Vaporize: every 10 s a 600 Radiation beam at an enemy within 30 m, scaled by the sentinel weapon's damage and multishot mods, no crit or status."),
    rule!("precept.fear_sense", WikiStated, FEAR_SENSE,
        "Fear Sense: every 10 s enemies within 25 m are marked for 25 s; the Kavat deals +200% damage to them per mark (marks add up), multiplying its other bonuses."),
    rule!("precept.pounce", WikiStated, POUNCE,
        "Pounce: every ~8 s the Kavat's attack deals 90% of its modded damage and stuns the enemy for 3.5 s."),
    rule!("precept.draining_bite", WikiStated, DRAINING_BITE,
        "Draining Bite: every 20 s an attack at 150% of the claws' modded damage that inflicts 5 Slash procs."),
    rule!("precept.proboscis", WikiStated, PROBOSCIS,
        "Proboscis: every ~8 s 100 damage to an enemy within 30 m."),
    rule!("precept.trample", WikiStated, TRAMPLE,
        "Trample: every ~8 s a 2.5 s dash of 160 damage with a forced Toxin proc to enemies in its path, scaled by the claws' base damage mods only."),
    rule!("precept.acidic_spittle", WikiStated, ACIDIC_SPITTLE,
        "Acidic Spittle: every 5 s 120 Corrosive at an enemy within 30 m that blinds it for 12 s; elemental and status mods apply, damage mods do not."),
    rule!("precept.arc_coil", WikiStated, ARC_COIL,
        "Arc Coil: about every second, 100 Electricity with 10% status to up to 7 enemies within 10 m."),
    rule!("precept.medi_ray", WikiStated, MEDI_RAY,
        "Medi-Ray: every 60 s the player heals 12% of max health over 4 s."),
    rule!("precept.protect", WikiStated, PROTECT,
        "Protect: every 6 s the Kubrow restores 15% of its max shields to the player twice, 1.5 s apart (30% in all), past full as overshields."),
    rule!("precept.vicious_bond", WikiStated, VICIOUS_BOND,
        "Vicious Bond: each companion melee hit strips 15% of the enemy's armor.",
        "Whether the strip stacks and lasts is not stated; the fight stacks it to 100% for good."),
    rule!("precept.tek_assault", WikiStated, TEK_ASSAULT,
        "Tek Assault: a lethal hit on the Kavat is ignored 60% of the time, and it is immune for 4 s."),
    rule!("companion.hunter_synergy", WikiStated, HUNTER_SYNERGY,
        "Hunter Synergy adds its share (30% at max rank) of the primary weapon's total modded critical chance to the companion's claws, after their other mods; the Incarnon form does not raise it."),
    rule!("ability.infection", WikiStated, SPORES,
        "Each spore deals the current damage per second to its host; it grows every second by the growth value per infected enemy (up to 7) and decays once no enemy is infected; a host that dies gives one spore to every enemy within the spread radius (at most 3 each), unless spores that spread to it killed it."),
    rule!("ability.spore_bursts", Assumed, NONE,
        "Spores tick once a second; kills, Toxic Lash hits and weapon hits that land on a spore make them spread (ability.spore_shots); a companion's kill does not spread them.",
        "Count spreads in the Simulacrum with and without shooting the spores (test 4)."),
    rule!("ability.burst_spreads", WikiStated, TOXIC_LASH,
        "While Toxic Lash is on, every weapon hit on an infected enemy bursts its spores and spreads them."),
    rule!("ability.infected_multiplier", WikiStated, MIASMA,
        "Miasma deals 400% damage to enemies with Spores, and spored enemies that die while sickened spread Spores."),
    rule!("ability.hologram_hits", WikiStated, HALL_OF_MIRRORS,
        "Each hologram repeats the active weapon's hits at its share of the damage (ranged: 2 holograms at 40%, melee: 4 at 20% at rank 3, times Ability Strength); crit and status chance fall by the same share while it is under 100%."),
    rule!("ability.hologram_stacks", Assumed, NONE,
        "Holograms copy the weapon as it stands, Galvanized stacks and arcane buffs included, and their hits trigger nothing for the player.",
        "The wiki says holograms do not get Galvanized or arcane stacks; measure a hologram's hit with stacks up."),
    rule!("ability.grow", WikiStated, VEX_ARMOR,
        "Growing buffs: Fury adds base damage per point of health lost and per ranged weapon kill, Scorn armor per point of shields lost and per melee kill, up to their caps."),
    rule!("ability.covenant", WikiStated, COVENANT,
        "Covenant: invulnerable for its duration, then flat crit chance of 5% plus 1.5% per 100 damage stopped (times Ability Strength), capped at 50%; x4 on weak points, capped at 200%."),
    rule!("ability.grow_absorbed", Assumed, NONE,
        "Covenant counts each blocked enemy hit at its damage before armor and reductions.",
        "Compare Covenant's shown total with the hits taken in the Simulacrum."),
    rule!("ability.whipclaw_combo", WikiStated, WHIPCLAW,
        "Whipclaw's damage is its base damage times Ability Strength, times its combo: +1x for each cast within 5 s of the last, up to 12x."),
    rule!("ability.whipclaw_reach", Assumed, NONE,
        "Whipclaw reaches its target wherever it is (the player closes in); every enemy within the explosion radius of the target is hit.",
        "The fight does not move the player."),
    rule!("ability.toxic_lash", WikiStated, TOXIC_LASH,
        "Toxic Lash adds an Extra Hit of Toxin (30% x Strength for guns, 60% for melee) to every weapon hit for its duration; each Extra Hit forces a Toxin proc that ticks on it, and a spored enemy takes the Extra Hit twice with one proc."),
    rule!("ability.miasma", WikiStated, MIASMA,
        "Miasma deals Viral damage each second to every enemy within range for its duration, with a guaranteed Viral proc."),
    rule!("ability.elemental_ward", WikiStated, ELEMENTAL_WARD,
        "Elemental Ward follows Chroma's element: Heat adds health (a share of base, with mods) and burns enemies within 5 m; Toxin adds reload speed (scaled by Duration); Cold adds armor (a share of base, with mods)."),
    rule!("ability.effigy", WikiStated, EFFIGY,
        "Effigy's sentry hits every enemy within 20 m five times a second with Chroma's element while it is out; Chroma keeps fighting."),
    rule!("ability.spectral_scream", WikiStated, SPECTRAL_SCREAM,
        "Spectral Scream streams Chroma's element (100% status) each second at enemies in its cone, 10 m x the cube root of Ability Range long; each enemy hit passes it to one other within 10 m; while it is channelled Chroma holsters his guns (melee still works)."),
    rule!("ability.eclipse", WikiStated, ECLIPSE,
        "Eclipse: Solar multiplies weapon damage (+200% x Strength, multiplicative with other bonuses); Lunar gives damage reduction (75% x Strength, cap 90%, 75% through the Helminth)."),
    rule!("ability.prism", WikiStated, PRISM,
        "Prism's lasers hit up to 20 enemies within range every 0.5 s for 12 s with Radiation; each hit adds +25% to every later hit; enemies nearby are blinded."),
    rule!("ability.pulse_ramp", WikiStated, PRISM,
        "A ramping pulse's n-th hit deals (1 + ramp x n) of its damage: Prism's first hit already deals 125%."),
    rule!("ability.ensnare", WikiStated, ENSNARE,
        "Ensnare holds its target and pulls in enemies around it, which pull in more; pulled enemies are held for 75% of the duration."),
    rule!("ability.strangledome", WikiStated, STRANGLEDOME,
        "Strangledome holds up to 26 enemies: +100% damage taken and its damage per second split between Impact, Puncture and Slash."),
    rule!("ability.fire_blast", WikiStated, FIRE_BLAST,
        "Fire Blast deals Heat with a guaranteed proc to every enemy within 25 m and strips 50% x Strength of their armor for good, up to 100%."),
    rule!("ability.armor_strip", WikiStated, FIRE_BLAST,
        "An armor strip removes that share of the enemy's armor for good; strips do not add up, the largest counts."),
    rule!("ability.immolation", WikiStated, IMMOLATION,
        "Immolation's heat rises 0.5% of the bar per second (+3%/s per Inferno cast, -2%/s and -50% heat per Fire Blast, never below 0.5%/s); its damage reduction goes linearly from min(50%, 40% x Strength) at no heat to min(90%, 85% x Strength) at full heat, where its energy drain grows by 0.4 energy/s every second, uncapped.",
        "The drain growth is scaled by Efficiency and Duration like a channel's drain (the article shows both icons without a formula)."),
    rule!("ability.inferno", WikiStated, INFERNO,
        "Inferno: meteors hit every enemy in a 67.5 degree cone within range, Impact and Heat with a sure Heat proc; each is ringed by fire that spreads to unringed enemies within 8 m (each with a fresh duration) and burns every enemy within 8 m of a ring each second (overlapping rings each burn), +100% at full Immolation heat taken at the cast; it costs 10 energy per enemy hit, at most 100."),
    rule!("ability.electric_shield", WikiStated, ELECTRIC_SHIELD,
        "Gun shots through Electric Shield (a 6 m wide wall) gain +50% Electricity damage and x2 critical damage; melee attacks do not."),
    rule!("ability.shock", WikiStated, SHOCK,
        "Shock deals Electricity with a guaranteed proc to its target and up to 5 chained enemies."),
    rule!("ability.discharge", WikiStated, DISCHARGE,
        "Discharge stuns every enemy within 20 m; stunned enemies shock each other with Electricity every 0.5 s."),
    rule!("ability.speed", WikiStated, SPEED,
        "Speed adds reload speed (25% x Strength) for its duration."),
    rule!("ability.penance", WikiStated, PENANCE,
        "Penance sacrifices the shields and overshields Harrow has at the cast and adds fire rate (35% x Strength) and reload speed (70% x Strength) for 4 s plus 1.54 s x Duration per 100 shields sacrificed, at most 120 s.",
        "Its heal and lifesteal are not modelled, so Harrow's survival with it is understated."),
    rule!("ability.condemn", WikiStated, CONDEMN,
        "Condemn's wave travels forward along the ground for its range (15-20 m x Range), 2.5 m wide x Range, and chains the enemies it reaches in place for its duration; each newly chained enemy gives 100-150 x Strength shields."),
    rule!("ability.gloom", WikiStated, GLOOM,
        "Gloom is a channelled aura from 4 m to 16 m x Range, growing at 2 m/s x Duration. Enemies inside are slowed 35% x Strength (at most 95%, none with Overguard); the player heals 5% x Strength of weapon and ability damage dealt; it drains 0.75 energy/s x Efficiency x Duration per enemy inside, at most 10."),
    rule!("ability.aura", WikiStated, GLOOM,
        "An aura holds every enemy inside its current radius while the cast is on: enemies that walk in are held, those outside are not."),
    rule!("ability.lifesteal", Assumed, GLOOM,
        "Life Steal heals a share of all weapon and ability damage dealt to shields and health, overkill not counted.",
        "Whether damage to shields heals and how overkill counts are not stated on the Gloom page."),
    rule!("ability.pillage", WikiStated, PILLAGE,
        "Pillage (Helminth: 50 energy) takes 25% x Strength of each reached enemy's current shields, or of its total armor once it has no shields, never Overguard; 0.5 s after the expansion ends the player gets the total as shields, the excess as overshields."),
    rule!("ability.pillage_radius", Assumed, PILLAGE,
        "Pillage's pulse starts at 8 m x Range and grows at 20 m/s for 2 s x Duration; line of sight is not checked.",
        "The wiki lists the growth speed for ranks 3-4 only and doesn't say whether Range scales it."),
    rule!("ability.pillage_stack", Assumed, PILLAGE,
        "Each Pillage takes another share of an enemy's total armor; the shares add up to 100%.",
        "The wiki doesn't say how repeated casts combine."),
    rule!("ability.line_wave", Assumed, CONDEMN,
        "A travelling wave (Condemn) is a strip from the player toward the nearest enemy, its stated width at the player and twice that at full range.",
        "The wiki says the wave grows in height and width as it travels but not by how much."),
    rule!("ability.recast_unaffected", Assumed, ENSNARE,
        "A holding ability kept up is cast again while it lasts whenever an enemy in its reach isn't held yet (Ensnare: \"cannot be recast on affected targets\"; Condemn gives shields only for newly chained enemies). Enemies already held stay held for their own time.",
        "The wiki doesn't say whether a new Ensnare ends the old instance; the fight keeps both."),
    rule!("ability.mesmer_skin", WikiStated, MESMER_SKIN,
        "Mesmer Skin has 6 x Strength charges (rounded up); each stops an enemy attack outright and gives 1 s of invulnerability."),
    rule!("ability.block_charges", WikiStated, MESMER_SKIN,
        "A blocking charge stops a whole enemy hit and is spent; the cast ends when the last one is."),
    rule!("ability.gem_companion_beam", WikiStated, PRISMATIC_GEM_ALLIES,
        "Companion weapon attacks make the Prismatic Gem fire too, one beam per ally with its own 0.4 s retarget delay; companions don't get the gem's status bonuses."),
    rule!("switch.time", WikiStated, HOLSTER,
        "Swapping between primary and secondary takes about 0.3 s; swapping between a gun and melee is instant.",
        ""),
    rule!("switch.rotation", Assumed, NONE,
        "With a loadout and no rotation, the player holds melee while an enemy is within its reach and the build's own weapon otherwise.",
        "Players swap for many reasons; give a rotation to test another habit."),
    rule!("switch.own_state", Assumed, NONE,
        "Each weapon keeps its own magazine, reserve and charges; a holstered weapon does not reload.",
        "Holstered-reload mods (Tactical Reload, the Synth set) and weapons that reload holstered are not modelled."),
    rule!("melee.reach", Assumed, NONE,
        "Melee reaches an enemy within its range (the export's range plus Range mods); in a loadout the player closes in on one up to the rotation's distance at 10 m/s first.",
        "The fight does not move the player; 10 m/s stands for a slide or bullet jump."),
    rule!("melee.hitbox", WikiStated, MELEE,
        "A melee strike's hitbox is obround: as long as the weapon's Range and as wide as its Sweep Radius (0.25 m on most weapons)."),
    rule!("melee.range_mods", WikiStated, MELEE,
        "Range mods (Reach, Primed Reach, Spring-Loaded Blade) add flat metres to a melee weapon's Range."),
    rule!("melee.follow_through", WikiStated, MELEE,
        "In one melee strike the n-th enemy hit takes Follow Through^(n - 1) of the damage; (heavy) slams and attacks that deal AoE or shoot projectiles are not affected."),
    rule!("melee.sweep_arc", Assumed, MELEE,
        "A light attack sweeps its hitbox through an arc in front of the player (realism melee_arc, 180 degrees by default) and hits every enemy within Range + Sweep Radius inside it; the player stands at Range from the target.",
        "Stance animations differ (stabs, spins, lunges) and are not in the data; a Simulacrum count of enemies hit per swing settles it."),
    rule!("melee.hit_order", Assumed, NONE,
        "Enemies in one strike are hit nearest first, which sets their Follow Through order.",
        "The real order follows the swing's direction."),
    rule!("melee.combo", WikiStated, MELEE_COMBO,
        "The melee combo counts melee hits; each refreshes its timer (5 s base, the weapon's own where it has one, plus Combo Duration bonuses, at least 0.1 s) and it resets to 0 when the timer runs out, holstered or not. Its multiplier is 1x below 20 hits, then +1x per 20 hits up to 12x at 220."),
    rule!("melee.combo_points", Assumed, NONE,
        "Each enemy a melee attack hits adds one point to the combo counter.",
        "Stances change points per hit; their multipliers are not in the data."),
    rule!("melee.attack_speed", WikiStated, MELEE,
        "Attack Speed mods (Fury, Primed Fury, Quickening) speed up a melee weapon's attacks: attacks per second x (1 + Attack Speed bonuses)."),
    rule!("melee.heavy_attack", WikiStated, MELEE,
        "A heavy attack deals the weapon's modded damage times its Heavy Attack Multiplier (the export's heavy attack damage over the light attack's total, every damage type alike) times the combo multiplier, and consumes the combo."),
    rule!("melee.heavy_wind_up", WikiStated, MELEE,
        "A heavy attack lands its Wind Up after the press: base wind-up / (1 + Wind Up Speed). Attack speed does not shorten the wind-up, only the time between heavy attacks; the combo timer is paused while winding up."),
    rule!("melee.heavy_no_combo", WikiStated, MELEE,
        "Connecting with a heavy attack does not add to the combo counter."),
    rule!("melee.heavy_efficiency", WikiStated, MELEE_COMBO,
        "Heavy Attack Efficiency keeps that share of the current combo after a heavy attack (40% at 160 leaves 64), capped at 90%."),
    rule!("melee.initial_combo", WikiStated, MELEE_COMBO,
        "Initial Combo is a minimum combo count when idle or after a combo reset; heavy attacks spend it and it regenerates at 40 points per second."),
    rule!("melee.heavy_only_lines", WikiStated, MELEE,
        "Mod lines worded \"on Heavy Attack\" (Killing Blow's +120% Melee Damage) count only for heavy attacks, not light attacks."),
    rule!("melee.heavy_crit_twice", WikiStated, MELEE,
        "Critical chance from True Steel's variants (lines marked \"x2 for Heavy Attacks\") and from Riven mods counts twice on heavy attacks."),
    rule!("melee.heavy_forced_slash", WikiStated, MELEE,
        "Heavy attacks force the procs the wiki lists for the weapon type's first heavy attack; the parts with Bleed force a Slash proc on their share of the damage (Nikana 100%, Machete 25%)."),
    rule!("melee.heavy_recovery", Assumed, NONE,
        "After a heavy attack lands, the next attack waits one light attack (1 / attack speed).",
        "Heavy attack animations are not in the data; time heavy attacks in a row in the Simulacrum."),
    rule!("melee.heavy_first_only", Assumed, MELEE,
        "Every heavy attack is the weapon type's first heavy attack (the export's heavy attack damage).",
        "The second heavy attack differs for some types (Dual Nikanas 12x then 6x, Sparring 12x then 15x) and the export gives only the first."),
    rule!("melee.combo_duration_percent", Assumed, NONE,
        "Percent Combo Duration bonuses (Corrupt Charge's -50%) scale the base plus flat bonuses: (base + flat) x (1 + percent).",
        "The wiki gives no formula for mixing flat and percent combo duration."),
    rule!("ability.rhino_stomp", WikiStated, RHINO_STOMP,
        "Rhino Stomp deals its Blast damage (x Strength) to every enemy within its range (x Range), unblocked and without falloff, and slows them by 97.5% for its duration (x Duration): marked enemies stop and attack 97.5% less often."),
    rule!("ability.rhino_stomp_inner", Assumed, NONE,
        "Rhino Stomp's first, inner damage instance (about 5 m, with falloff and blocked by walls) is left out; only the second, full-range instance is dealt.",
        "The wiki gives the inner radius only at rank 3 and no falloff figure; leaving it out understates Stomp's damage up close."),
    rule!("ability.terrify", WikiStated, TERRIFY,
        "Terrify panics up to 20 enemies (x Strength) within 15 m (x Range), nearest first, for 25 s (x Duration): they do not attack and lose 60% (x Strength) of their armor while panicked, all of it at 167% Strength."),
    rule!("ability.mark_strip_largest", Assumed, ARMOR,
        "A temporary armor reduction (Terrify) and a lasting strip (Fire Blast, Sunder precepts) do not add: the largest counts.",
        "The Terrify article says its reduction adds to Corrosive Projection's; whether two ability strips add is not stated. Taking the largest understates armor loss when both are on."),
    rule!("ability.soul_punch", WikiStated, SOUL_PUNCH,
        "Soul Punch hits the nearest enemy within 50 m (x Range) for 500 Impact (x Strength)."),
    rule!("ability.soul_punch_execute", Assumed, NONE,
        "Soul Punch's execute on enemies at or below 25% health, its 50 Impact projectile and 100 Impact burst around the target, the projectile hitting more enemies on its way (each doubling its damage) and the Shadows it marks are left out.",
        "They depend on where enemies stand in a line and on Shadows of the Dead, which is not modelled yet; leaving them out understates Soul Punch."),
    rule!("ability.magnetize", WikiStated, MAGNETIZE,
        "Magnetize (targeted) holds one enemy in place for 15 s (x Duration) and gives it 2x (x Strength) damage vulnerability; only that enemy is vulnerable."),
    rule!("ability.magnetize_field", WikiStated, MAGNETIZE,
        "Magnetize's 4 m (x Range) field stores 25% of the damage of every bullet that hits an enemy inside it, before crits and damage type bonuses, explosive weapons excepted; it deals the stored total per second as Magnetic damage, in half-second ticks, to every enemy inside, down to 50% at its edge. If the held enemy dies, the field explodes at its end for 300 Blast (x Strength) plus the stored total for each enemy each tick hit, within 15 m."),
    rule!("ability.magnetize_store", Assumed, NONE,
        "The field counts only the player's own main-attack bullets, and its explosion falls off by half at the edge of its 15 m radius.",
        "The wiki gives no falloff figure for the explosion and does not say whether companions' shots are stored."),
    rule!("ability.magnetize_no_drain", WikiStated, MAGNETIZE,
        "The field keeps everything it stored until it ends: each half-second tick deals half the stored total, and the article's worked example (one 1000-damage shot stores 250; 20 ticks on one enemy make the explosion 300 + 20 x 1000 x 0.25) only holds if nothing drains.",
        "Simulacrum test 11 (one shot, then watch the ticks) would confirm it in game."),
    rule!("ability.polarize", WikiStated, POLARIZE,
        "Polarize's pulse deals 400 True damage (x Strength) to every enemy it reaches: 8 m (x Range) at once, then 5.9 m/s for 5 s (x Duration)."),
    rule!("ability.polarize_parts", Assumed, NONE,
        "Polarize's shield explosion (2.5x the shields it removed, as Magnetic), its armor removal on hit enemies, its shards and the shields it restores are left out; the pulse lands at once rather than spreading.",
        "Those parts depend on enemy shields and on shards the player walks over; leaving them out understates Polarize against shielded enemies."),
    rule!("realism.gauss_battery", Assumed, NONE,
        "Gauss keeps his battery at 75% (the build's `battery` sets it): Redline, Kinetic Plating and Thermal Sunder use the value at that level.",
        "The battery rises with sprinting and falls with casts and Redline's drain; 75% is a guess at sustained play, between the 80% redline mark and what casts drain. Set it lower for a build that rarely sprints."),
    rule!("ability.redline", WikiStated, REDLINE,
        "Redline gives guns up to 75% fire rate, melee up to 40% attack speed and up to 50% reload speed, each from 1/5 of the top at an empty battery to the top at full; the wiki scales these bonuses with Ability Duration, as it does the 30 s it lasts."),
    rule!("ability.redline_parts", Assumed, NONE,
        "Redline's casting speed bonus, its electric bolts while the battery is above 80% and its battery locking are left out.",
        "The bolts depend on a battery above the default; leaving them out understates Redline at full battery."),
    rule!("ability.thermal_sunder", WikiStated, THERMAL_SUNDER,
        "Thermal Sunder deals 300-1500 Heat (or 150-750 Cold) by battery level, x Strength, with a guaranteed proc, to every enemy within 12 m (x Range) at the cast."),
    rule!("ability.thermal_sunder_parts", Assumed, NONE,
        "Thermal Sunder's damage over time inside the shrinking area, the bonus from Heat procs already on the enemy, and the Blast combination of Heat and Cold are left out.",
        "The area damage shrinks with the area and the Heat bonus compounds across recasts; leaving them out understates Thermal Sunder on repeated casts."),
    rule!("ability.kinetic_plating", WikiStated, KINETIC_PLATING,
        "Kinetic Plating reduces Impact, Puncture, Slash, Cold, Heat and Blast damage by min + (max - min) x battery, the minimum 20% x Strength (at most 50%) and the maximum 100% x Strength (at most 100%), for 30 s (x Duration)."),
    rule!("ability.kinetic_plating_types", Assumed, NONE,
        "Kinetic Plating's reduction applies to all incoming damage.",
        "It does not stop Toxin, Electricity, Corrosive, Gas, Magnetic, Radiation or Viral; against enemies that deal those it overstates survival. Incoming damage has no per-type split yet."),
    rule!("ability.celestial_twin", WikiStated, CELESTIAL_TWIN,
        "Celestial Twin fights with the player's mods at 0.5x damage, with crit and status chance whole, and lasts until it dies."),
    rule!("ability.twin_hits", Assumed, NONE,
        "The twin repeats the player's hits on the same target at 0.5x for the share of time a summon spends attacking (companion.attack_rate), and is never killed.",
        "In game it fights with Wukong's other weapon, picks its own targets and can die; this is a stand-in until a Simulacrum test measures its damage."),
    rule!("ability.defy", WikiStated, DEFY,
        "Defy makes Wukong invulnerable for 2 s (x Duration) and then gives him 1.5x (x Strength) the damage it stopped as armor, at least 100 and at most 1,500, for 25 s (x Duration)."),
    rule!("ability.defy_parts", Assumed, NONE,
        "Defy's armor is 100 plus 1.5x the damage stopped (not the larger of the two), and its spin deals only the 500 minimum as Impact.",
        "The spin's damage is 7.5x the damage stopped and its type is not given; leaving that out understates Defy."),
    rule!("ability.primal_fury", WikiStated, PRIMAL_FURY,
        "Primal Fury gives the Iron Staff, an Exalted melee weapon, and drains 5 energy per second while on."),
    rule!("ability.wrathful_advance", WikiStated, WRATHFUL_ADVANCE,
        "Wrathful Advance adds 200% (x Strength) final critical chance, after mods, to melee weapons for 10 s (x Duration)."),
    rule!("ability.wrathful_advance_strike", Assumed, NONE,
        "Wrathful Advance's teleport heavy attack is left out; the cast only gives the crit bonus.",
        "It is one heavy attack per cast; leaving it out slightly understates melee damage."),
    rule!("ability.collective_curse", WikiStated, COLLECTIVE_CURSE,
        "Collective Curse chains the enemies in a 65 degree cone up to 25 m (x Range) for 25 s (x Duration); the player's weapon and ability damage to one of them reaches every other at 50% (x Strength, at most 100%), ignoring armor; status damage and Overguard damage are not shared."),
    rule!("ability.curse_share", Assumed, NONE,
        "Shared damage is a share of what the hit actually took from the enemy (not overkill) and goes to shields and then health like True damage.",
        "The wiki says shield damage spreads to shields and health damage to health only; mixing them changes little against unshielded enemies."),
    rule!("melee.combo_duration_any_slot", WikiStated, PRIMARY_DEXTERITY,
        "Combo Duration from any equipped weapon counts, an arch-gun that is never deployed included (Primary Dexterity: up to +30 s from primary, secondary and arch-gun)."),
    rule!("mods.decay_one_stack", WikiStated, PRIMARY_DEXTERITY,
        "Primary and Secondary Dexterity: each melee kill adds a stack and refreshes the timer; when it runs out one stack is lost and the timer starts again."),
    rule!("mods.other_slot", WikiStated, FURAX_BODY_COUNT,
        "An effect worded for another weapon slot (\"+45% Fire Rate for Secondary Weapons\", \"to Pistols\") acts on that slot's weapon in the loadout."),
    rule!("mods.slot_kill", Assumed, NONE,
        "\"On Melee Kill\" (and primary, secondary) counts kills whose last damage came from a weapon of that slot, its status ticks included; a companion's claws count as melee.",
        "Kills by abilities do not count."),
    rule!("mods.on_equip", WikiStated, VIGOROUS_SWAP,
        "On Equip effects (Vigorous Swap) start when a gun swap ends and refresh on the next swap; they act on guns only."),

    // ability realism
    rule!("frame.cast_times", WikiStated, COVENANT,
        "Cast animations the articles state: Covenant 3 s, Miasma 1.5 s, Razorwing 1.4 s; Discharge, Magnetize, Polarize, Toxic Lash and Tribute 1 s; each divided by (1 + Casting Speed).",
        "Articles: Covenant@2821447, Miasma@2821586, Razorwing@2822521, Discharge@2821598, Magnetize@2821494, Polarize@2821495, Toxic Lash@2833607, Tribute@2821454; formula Abilities@2825540."),
    rule!("frame.casting_speed", WikiStated, ABILITIES,
        "Casting time is the base animation time divided by (1 + Casting Speed bonus)."),
    rule!("frame.one_handed", WikiStated, ONE_HANDED,
        "One-handed abilities (Spores, Toxic Lash, Vex Armor, Condemn, Magnetize, Polarize, Shock, Soul Punch: each article is in Category:One-Handed Abilities) are cast while the player keeps firing and reloading; other casts stop the weapon for their animation.",
        "Only one cast at a time: a second ability waits for a one-handed cast to finish."),
    rule!("frame.energy_regen", WikiStated, ENERGY,
        "Warframes do not regenerate energy by default; mods such as Energy Siphon (+0.6/s) give regeneration, which stops while most channelled abilities are on (Effigy, Spectral Scream, Immolation at full heat) and for about 1 s after each cast. Energy orbs are not regeneration and keep coming.",
        "Energy Siphon's \"Squad receives +0.6 Energy Regen/s\" is read as energy per second (older imports read it as +60% Energy Max)."),
    rule!("realism.no_orbs_simulacrum", WikiStated, SIMULACRUM,
        "The Simulacrum has energy, health and ammo dispensers on its spawn stage and its enemies drop no orbs; Simulacrum test plans turn orbs off, and energy_per_s 0 models a test where the player does not walk back to the dispensers."),
    rule!("orb.drops", Assumed, PICKUPS,
        "A killed enemy drops an energy orb 10.85% of the time and no health orb; an Eximus drops an energy orb and two health orbs.",
        "The Pickups drop table gives the Eximus row (100% energy, 200% health) and the Sniper row (10.85% energy, 0% health); the rows for normal, light and heavy units are blank, so every non-Eximus unit is taken as the Sniper row (the page's 159-kill sample found 9.43% energy and no health orbs)."),
    rule!("orb.values", WikiStated, PICKUPS,
        "An energy orb restores 25 energy (times an active energy multiplier such as Nourish) and a health orb 50 health, at once, up to the maximum."),
    rule!("realism.orb_pickup", Assumed, NONE,
        "The player picks up a dropped orb with the realism share orb_pickup (casual 50%, good 70%, perfect 100%), orb_delay seconds after the kill (5, 3, 1.5 s).",
        "How often a player walks over orbs, and how soon, depends on the mission, the map and Vacuum; a guess."),
    rule!("orb.equilibrium", WikiStated, EQUILIBRIUM,
        "Equilibrium: a health orb also gives 110% of its base value as energy, an energy orb 110% as health, rounded down."),
    rule!("orb.energize", WikiStated, ENERGIZE,
        "Arcane Energize: on an energy orb, a 60% chance of 150 more energy, then 15 s before it can again; the extra energy is not an orb."),
    rule!("orb.health_conversion", WikiStated, HEALTH_CONVERSION,
        "Health Conversion: each health orb adds 450 armor, up to 3 stacks; health damage takes one stack 3 s later, one at a time."),
    rule!("ability.spores_recast", WikiStated, SPORES,
        "Recasting Spores on a live outbreak costs half its energy, takes away 20% of its damage per second (20% - 10% x (Strength - 100%), at least 5%) and grows a new set of spores on its target, up to 12 on one enemy; the target is a host whose death spreads them."),
    rule!("ability.spores_recast_timing", Assumed, NONE,
        "A player recasts Spores on a live outbreak while fewer than 7 enemies (the growth cap) are infected and an uninfected enemy is within cast range, at most every 2 s, aiming at the nearest uninfected one.",
        "How a player plays it; a player watching the infection meter may recast more or less often."),
    rule!("ability.spore_shots", Assumed, SPORES,
        "A weapon hit on an infected enemy bursts one of its spores, spreading them as a death would, with a 5% chance per spore it carries, at most 30%.",
        "The wiki says shooting or hitting a spore bursts it; how often an aimed shot lands on a spore is the guess. Simulacrum test 4 step 3."),
    rule!("extra_hit.forced_proc", WikiStated, TOXIC_LASH,
        "An Extra Hit with a guaranteed proc (Toxic Lash) procs once per hit (every multishot pellet); the DoT ticks on the Extra Hit: half of it, times the type's mods, faction once more and Status Damage."),
    rule!("ability.cone_aim", Assumed, NONE,
        "A cone ability is aimed at the nearest enemy at the cast (and for a channel, again at each tick), from the player's position.",
        "Players aim at a group; with enemies coming from one side the nearest enemy is in it."),
    rule!("ability.scream_cone", Assumed, SPECTRAL_SCREAM,
        "Spectral Scream's cone is 60 degrees wide.",
        "The article gives its length and how far Chroma can turn it (90 degrees to each side), not its width."),
    rule!("ability.inferno_rings", Assumed, INFERNO,
        "Inferno's rings are at their full 8 m from the cast (the growth is not modelled) and spread once a second.",
        "The rings grow to 8 m over a time that Duration slows; the article gives no growth rate."),
    rule!("ability.effigy_status", Assumed, EFFIGY,
        "Effigy's sentry hits have a 10% status chance.",
        "The article lists its status chance as \"?%\"; count procs on one dummy in the Simulacrum to settle it."),
    rule!("ability.whipclaw_marks", WikiStated, WHIPCLAW,
        "Whipclaw deals 200% damage to Ensnared enemies; when it hits an enemy held by Strangledome, every other enemy in that dome takes 50% of the hit, with crit and status rolled for each; Strangledome's +100% vulnerability does not apply to Whipclaw."),
    rule!("ability.wall_placement", Assumed, ELECTRIC_SHIELD,
        "Electric Shield is placed 2 m from the player towards the nearest enemy at the cast and the player stays behind it; a shot goes through it when its target is farther than the wall and within the wall's width as seen from the player.",
        "Where a player puts the wall; a player who carries it (hold cast) or keeps moving gets fewer shots through."),
    rule!("ability.penance_sacrifice", WikiStated, PENANCE,
        "Penance's duration is set by the shields and overshields at the cast, which it removes."),
];

pub fn rule(id: &str) -> Option<&'static Rule> {
    RULES.iter().find(|r| r.id == id)
}

// ------------------------------------------------------------ alternatives

/// Another reading of a rule that the engine can run instead, so a test can
/// tell the two apart and a sensitivity check can show what is at stake.
#[derive(Debug, Clone, Serialize)]
pub struct Alternative {
    pub rule: &'static str,
    pub name: &'static str,
    pub statement: &'static str,
}

macro_rules! alt {
    ($rule:literal, $name:literal, $statement:literal) => {
        Alternative { rule: $rule, name: $name, statement: $statement }
    };
}

pub static ALTERNATIVES: &[Alternative] = &[
    alt!(
        "enemy.aim_graph",
        "high",
        "The aim curves at full size (no 0.1 scale): a Lancer at 15 m lands about half its shots."
    ),
    alt!("ability.spore_shots", "never", "Weapon hits never burst a spore; only kills and Toxic Lash spread Spores."),
    alt!("dot.first_tick", "on_proc", "The first DoT tick lands when the proc is applied, so 6 s gives 7 ticks."),
    alt!("status.distribution_quantized", "unrounded", "Proc weights use the damage values before 1/32 rounding."),
    alt!("timing.magazine_rounding", "floor", "Modded magazine capacity rounds down."),
    alt!(
        "defense.armor_strip",
        "additive",
        "Strips add up: net armor = armor × (1 − (ability strip + Corrosive strip + Heat strip))."
    ),
    alt!("elements.buffs_after_mods", "before_mods", "Elemental damage from buffs joins the order before all mods."),
    alt!("tau.which_physical", "last", "Tau pairs with the last modded physical type in slot order."),
    alt!(
        "elements.multi_stat_mod",
        "listed_order",
        "A mod with several element stats places them in the order they are listed."
    ),
    alt!(
        "defense.shield_modifier",
        "health_only",
        "Faction damage-type modifiers apply to health only, not to shields or Overguard."
    ),
    alt!(
        "timing.burst_delay_unmodded",
        "scaled",
        "Fire rate bonuses shorten the delay between shots inside a burst too."
    ),
    alt!(
        "electricity.stops_on_death",
        "continues",
        "An Electricity proc keeps ticking where its host died, like a Gas cloud."
    ),
    alt!("companion.attack_rate", "always", "The companion attacks at its weapon's full fire rate the whole fight."),
    alt!(
        "player_status.puncture",
        "literal",
        "Puncture on the player cuts what the player deals to 30% (x0.3) for 10 s."
    ),
    alt!("companion.retarget", "instant", "The companion switches targets instantly and is always within reach."),
    alt!("companion.aggro", "never", "Enemies attack only the player; the companion is never incapacitated."),
    alt!(
        "companion.no_player_triggers",
        "status_triggers",
        "Companion hits that apply a status give the player's On <Status> Effect arcanes a stack (Cascadia Flare)."
    ),
    alt!(
        "mods.sim_triggers",
        "refresh_all",
        "Each new stack of a triggered mod or arcane refreshes the timer of all its stacks."
    ),
];

pub fn alternatives_of(rule: &str) -> impl Iterator<Item = &'static Alternative> + '_ {
    ALTERNATIVES.iter().filter(move |a| a.rule == rule)
}

fn find_alternative(rule: &str, name: &str) -> Option<&'static Alternative> {
    ALTERNATIVES.iter().find(|a| a.rule == rule && a.name == name)
}

/// Checks a build's `assume` map: every key a rule with that alternative.
pub fn check_alternatives(assume: &BTreeMap<String, String>) -> Result<(), String> {
    for (rule_id, name) in assume {
        if rule(rule_id).is_none() {
            return Err(format!("unknown rule {rule_id}"));
        }
        if name != "default" && find_alternative(rule_id, name).is_none() {
            let known: Vec<_> = alternatives_of(rule_id).map(|a| a.name).collect();
            return Err(format!(
                "rule {rule_id} has no alternative \"{name}\" (known: default{})",
                known.iter().map(|k| format!(", {k}")).collect::<String>()
            ));
        }
    }
    Ok(())
}

/// The alternative in effect for `id`: the build's choice ("default" forces
/// the registry's rule), else one a test adopted, else none.
pub fn alt(assume: &BTreeMap<String, String>, id: &str) -> Option<&'static str> {
    if let Some(name) = assume.get(id) {
        return find_alternative(id, name).map(|a| a.name);
    }
    let o = OVERRIDES.read().ok()?;
    o.get(id).and_then(|x| x.adopted.as_deref()).and_then(|n| find_alternative(id, n)).map(|a| a.name)
}

// ------------------------------------------------------------ overrides

/// What tests have established about a rule, stored in the database and
/// loaded at start-up. It takes precedence over the registry's status.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Override {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<RuleStatus>,
    /// An alternative a test showed to be right; the engine uses it by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adopted: Option<String>,
    /// Why the rule must be checked again (a patch touched it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs_recheck: Option<String>,
    /// Data version the deciding test ran on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_version: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<i64>,
}

static OVERRIDES: LazyLock<RwLock<BTreeMap<String, Override>>> = LazyLock::new(Default::default);

/// Replaces the overrides in effect (from the database).
pub fn set_overrides(map: BTreeMap<String, Override>) {
    if let Ok(mut o) = OVERRIDES.write() {
        *o = map;
    }
}

pub fn override_of(id: &str) -> Option<Override> {
    OVERRIDES.read().ok()?.get(id).cloned()
}

/// The status in effect: a test's verdict, else the registry's.
pub fn status(id: &str) -> RuleStatus {
    override_of(id).and_then(|o| o.status).or_else(|| rule(id).map(|r| r.status)).unwrap_or(RuleStatus::Assumed)
}

/// The rule as in effect: status from tests, statement of the adopted
/// alternative if a test adopted one.
pub fn effective(id: &str) -> Option<Rule> {
    let mut r = rule(id)?.clone();
    if let Some(o) = override_of(id) {
        if let Some(s) = o.status {
            r.status = s;
        }
        if let Some(a) = o.adopted.as_deref().and_then(|n| find_alternative(id, n)) {
            r.statement = a.statement;
        }
    }
    Some(r)
}

/// Builds the report for a set of rule ids under a build's alternatives.
pub fn report_for<'a>(ids: impl IntoIterator<Item = &'a str>, assume: &BTreeMap<String, String>) -> RulesReport {
    let mut out = RulesReport::default();
    for id in ids {
        let Some(r) = effective(id) else { continue };
        out.used.push(r.id);
        if let Some(a) = alt(assume, r.id) {
            out.alternatives.insert(r.id, a);
        }
        let recheck = override_of(r.id).and_then(|o| o.needs_recheck);
        let flagged = r.status.uncertain() || recheck.is_some();
        if let Some(why) = recheck {
            out.recheck.insert(r.id, why);
        }
        if flagged {
            out.assumed.push(r);
        }
    }
    out
}

/// The rules one calculation used, in a stable order.
#[derive(Debug, Clone, Default)]
pub struct RulesUsed(BTreeSet<&'static str>);

impl RulesUsed {
    pub fn add(&mut self, id: &'static str) {
        debug_assert!(rule(id).is_some(), "unknown rule {id}");
        self.0.insert(id);
    }

    pub fn ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.0.iter().copied()
    }

    pub fn report(&self, assume: &BTreeMap<String, String>) -> RulesReport {
        report_for(self.ids(), assume)
    }

    /// Adds `id` and returns the alternative in effect for it, if any.
    pub fn alt(&mut self, assume: &BTreeMap<String, String>, id: &'static str) -> Option<&'static str> {
        self.add(id);
        alt(assume, id)
    }
}

/// What a result carries: every rule id used, the uncertain ones (assumed or
/// contradicted) in full, alternatives in effect and rules a patch touched.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RulesReport {
    pub used: Vec<&'static str>,
    pub assumed: Vec<Rule>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub alternatives: BTreeMap<&'static str, &'static str>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub recheck: BTreeMap<&'static str, String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternatives_name_known_rules() {
        let mut seen = BTreeSet::new();
        for a in ALTERNATIVES {
            assert!(rule(a.rule).is_some(), "{} is not a rule", a.rule);
            assert!(seen.insert((a.rule, a.name)), "duplicate {}={}", a.rule, a.name);
            assert_ne!(a.name, "default");
        }
        let mut m = BTreeMap::new();
        m.insert("dot.first_tick".to_string(), "on_proc".to_string());
        assert!(check_alternatives(&m).is_ok());
        assert_eq!(alt(&m, "dot.first_tick"), Some("on_proc"));
        m.insert("dot.first_tick".to_string(), "sometimes".to_string());
        assert!(check_alternatives(&m).is_err());
    }

    #[test]
    fn ids_are_unique_and_sourced() {
        let mut seen = BTreeSet::new();
        for r in RULES {
            assert!(seen.insert(r.id), "duplicate {}", r.id);
            if r.status != RuleStatus::Assumed {
                assert!(!r.source.is_empty(), "{} needs a source", r.id);
            }
            if r.status == RuleStatus::Assumed {
                assert!(!r.note.is_empty() || r.source.is_empty(), "{} should say what would settle it", r.id);
            }
        }
    }
}
