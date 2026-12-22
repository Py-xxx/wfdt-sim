//! Links that can't be derived from the data, each from a wiki article
//! (with its revision). They say only that a link exists; how much it is
//! worth comes from the simulator, and what it can't simulate is listed.

/// A hand-tagged item: matched by name (case-insensitive) on any part.
pub struct Hand {
    pub item: &'static str,
    /// What kind of part the item is, for searches that list it.
    pub kind: crate::PartKind,
    pub produces: &'static [&'static str],
    pub uses: &'static [&'static str],
    pub hinders: &'static [&'static str],
    pub source: &'static str,
    /// What the simulator leaves out of this link, if anything.
    pub not_simulated: Option<&'static str>,
    /// What it goes on (`melee`), empty for anything.
    pub fits: &'static [&'static str],
}

/// Links between tags: a producer of the first works against a user of the
/// second (slowed enemies are pulled less far by Cordon).
pub struct TagHinder {
    pub tag: &'static str,
    pub against: &'static str,
    pub source: &'static str,
}

pub const HUNTER_SYNERGY: &str = "https://wiki.warframe.com/w/Hunter_Synergy?oldid=2738023";
pub const PRISMATIC_GEM: &str = "https://wiki.warframe.com/w/Prismatic_Gem?oldid=2821928";
pub const CORDON: &str = "https://wiki.warframe.com/w/Cordon?oldid=2780745";
pub const CONDITION_OVERLOAD: &str = "https://wiki.warframe.com/w/Condition_Overload?oldid=2836791";

pub static HAND: &[Hand] = &[
    // "grants the Companion a Critical Chance bonus based on the total
    // Critical Chance of the player's Primary Weapon".
    Hand {
        item: "Hunter Synergy",
        kind: crate::PartKind::CompanionMod,
        produces: &[],
        uses: &["primary_crit"],
        hinders: &[],
        source: HUNTER_SYNERGY,
        not_simulated: None,
        fits: &[],
    },
    // "Prismatic Gem reacts to weapon attacks made by Companions"; one beam
    // per ally; status-activated arcanes refresh on each beam.
    Hand {
        item: "Prismatic Gem",
        kind: crate::PartKind::Cast,
        produces: &[],
        uses: &["companion_hit"],
        hinders: &[],
        source: PRISMATIC_GEM,
        not_simulated: None,
        fits: &[],
    },
    // "Status procs may originate from any source ... abilities, companions".
    Hand {
        item: "Condition Overload",
        kind: crate::PartKind::Mod,
        // A melee mod.
        produces: &[],
        uses: &["status_variety"],
        hinders: &[],
        source: CONDITION_OVERLOAD,
        not_simulated: None,
        fits: &["melee"],
    },
    // Cordon pulls enemies 15 m; the pull follows enemy movement speed.
    Hand {
        item: "Cordon",
        kind: crate::PartKind::Cast,
        produces: &["group"],
        uses: &["enemy_movement"],
        hinders: &[],
        source: CORDON,
        not_simulated: Some("enemy pulls and movement speed are not simulated"),
        fits: &[],
    },
];

pub static TAG_HINDERS: &[TagHinder] = &[
    // "Slowing an enemy will reduce how far they are pulled".
    TagHinder { tag: "slow", against: "enemy_movement", source: CORDON },
];

pub fn find(name: &str) -> Option<&'static Hand> {
    HAND.iter().find(|h| h.item.eq_ignore_ascii_case(name.trim()))
}
