//! Warframe stats from real records (fixtures/frame_m14.json): Archon Shard
//! flat values, squad auras, Precision Intensify, Catalyzing Shields and
//! Adaptation (M14 fixes).

use wf_core::{Ability, Mod, Warframe};
use wf_engine::frame::resolve_frame;
use wf_engine::rules::RulesUsed;
use wf_engine::{Catalog, FrameBuild, ResolvedFrame};

struct Fixture {
    warframe: Warframe,
    abilities: Vec<Ability>,
    mods: Vec<Mod>,
}

impl Catalog for Fixture {
    fn weapons(&self, _: &str) -> Vec<wf_core::Weapon> {
        vec![]
    }
    fn mods(&self, name: &str) -> Vec<Mod> {
        self.mods.iter().filter(|m| m.name.eq_ignore_ascii_case(name)).cloned().collect()
    }
    fn warframes(&self, name: &str) -> Vec<Warframe> {
        (self.warframe.name.eq_ignore_ascii_case(name)).then(|| self.warframe.clone()).into_iter().collect()
    }
    fn ability(&self, name: &str) -> Option<Ability> {
        self.abilities.iter().find(|a| a.name.eq_ignore_ascii_case(name)).cloned()
    }
}

fn fixture() -> Fixture {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/frame_m14.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    Fixture {
        warframe: serde_json::from_value(v["warframe"].clone()).unwrap(),
        abilities: serde_json::from_value(v["abilities"].clone()).unwrap(),
        mods: serde_json::from_value(v["mods"].clone()).unwrap(),
    }
}

fn frame(json: serde_json::Value) -> (ResolvedFrame, Vec<&'static str>) {
    let fb: FrameBuild = serde_json::from_value(json).unwrap();
    let mut rules = RulesUsed::default();
    let rf = resolve_frame(&fixture(), &fb, &mut rules).unwrap();
    (rf, rules.ids().collect())
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// frame.flat_after (Archon Shard@2825218): "+225 Armor" adds 225 after
/// Vitality's percentage; Health Regen is flat per second.
#[test]
fn archon_shards_are_flat_after_percentages() {
    let (plain, _) = frame(serde_json::json!({"warframe": "Nova Prime", "mods": ["Vitality"]}));
    let (sharded, rules) = frame(serde_json::json!({
        "warframe": "Nova Prime", "mods": ["Vitality"],
        "shards": ["+225 Armor", "+225 Max Health", "+225 Shield Capacity", "+75 Energy Max", "+7.5 Health Regen/s"]
    }));
    let (a, b) = (&plain.stats, &sharded.stats);
    assert!(close(b.armor, a.armor + 225.0), "{} vs {}", b.armor, a.armor);
    assert!(close(b.health, a.health + 225.0), "{} vs {}", b.health, a.health);
    assert!(close(b.shield, a.shield + 225.0));
    assert!(close(b.energy_max, a.energy_max + 75.0));
    assert!(close(b.health_regen, 7.5));
    assert!(rules.contains(&"frame.flat_after"));
    // Percentage shards still add to the other Strength bonuses.
    let (s, _) = frame(serde_json::json!({"warframe": "Nova Prime", "shards": ["+15% Ability Strength"]}));
    assert!(close(s.stats.strength, 1.15));
}

/// frame.squad_aura: Energy Siphon's "Squad receives +0.6 Energy Regen/s"
/// reaches the player.
#[test]
fn energy_siphon_gives_the_player_regen() {
    let (f, rules) = frame(serde_json::json!({"warframe": "Nova Prime", "mods": ["Energy Siphon"]}));
    assert!(close(f.stats.energy_regen, 0.6), "{}", f.stats.energy_regen);
    assert!(rules.contains(&"frame.squad_aura"));
}

/// frame.slot_strength: Precision Intensify counts for the 4th ability only,
/// a Helminth ability placed there included.
#[test]
fn precision_intensify_is_for_the_fourth_ability() {
    let (f, rules) = frame(serde_json::json!({"warframe": "Nova Prime", "mods": ["Intensify", "Precision Intensify"]}));
    let s = &f.stats;
    assert!(close(s.strength, 1.3), "{}", s.strength);
    assert!(close(s.slot_strength[3], 0.9));
    assert!(close(s.for_slot(3).strength, 2.2));
    assert!(close(s.for_slot(0).strength, 1.3));
    assert!(rules.contains(&"frame.slot_strength"));
    // Molecular Prime is Nova's 4th; Roar in its place gets the bonus too.
    assert_eq!(f.abilities[3].ability.name, "Molecular Prime");
    let (h, _) = frame(serde_json::json!({
        "warframe": "Nova Prime", "mods": ["Precision Intensify"],
        "helminth": {"replaces": "Molecular Prime", "ability": "Roar"}
    }));
    assert_eq!(h.abilities[3].ability.name, "Roar");
    assert!(close(h.stats.for_slot(3).strength, 1.9));
}

/// frame.catalyzing_shields: x0.2 max shields after other bonuses, and a
/// fixed 1.33 s gate.
#[test]
fn catalyzing_shields_cuts_shields_and_fixes_the_gate() {
    let (plain, _) = frame(serde_json::json!({"warframe": "Nova Prime"}));
    let (c, rules) = frame(serde_json::json!({"warframe": "Nova Prime", "mods": ["Catalyzing Shields"]}));
    assert!(close(c.stats.shield, plain.stats.shield * 0.2), "{} vs {}", c.stats.shield, plain.stats.shield);
    assert!(close(c.stats.fixed_gate.unwrap(), 4.0 / 3.0));
    assert!(rules.contains(&"frame.catalyzing_shields"));
    assert!(plain.stats.fixed_gate.is_none());
}

/// frame.adaptation: 10% per hit for 20 s, up to 90%, read from the mod text.
#[test]
fn adaptation_is_read_from_its_text() {
    let (f, rules) = frame(serde_json::json!({"warframe": "Nova Prime", "mods": ["Adaptation"]}));
    let a = f.stats.adaptation.expect("adaptation");
    assert!(close(a.per_hit, 0.1) && close(a.seconds, 20.0) && close(a.cap, 0.9), "{a:?}");
    assert!(rules.contains(&"frame.adaptation"));
    assert!(!f.notes.iter().any(|n| n.contains("Adaptation")), "{:?}", f.notes);
}

/// orb.equilibrium, orb.energize, orb.health_conversion: read from the mods'
/// own text at max rank.
#[test]
fn orb_mods_are_read_from_their_text() {
    let (rf, rules) = frame(serde_json::json!({
        "warframe": "Nova Prime", "mods": ["Equilibrium", "Health Conversion"], "arcanes": ["Arcane Energize"]
    }));
    let o = rf.stats.orbs;
    assert!(close(o.equilibrium, 1.1), "{o:?}");
    let e = o.energize.unwrap();
    assert!(close(e.chance, 0.6) && close(e.energy, 150.0) && close(e.cooldown, 15.0), "{e:?}");
    let h = o.health_conversion.unwrap();
    assert!(close(h.armor, 450.0) && h.stacks == 3 && close(h.seconds, 3.0), "{h:?}");
    for r in ["orb.equilibrium", "orb.energize", "orb.health_conversion"] {
        assert!(rules.contains(&r), "{r}");
    }
    let (plain, _) = frame(serde_json::json!({"warframe": "Nova Prime"}));
    assert!(plain.stats.orbs.is_none());
}
