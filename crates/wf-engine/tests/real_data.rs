//! The calculator on imported records: the importer's trimmed real-data
//! fixtures, merged in memory, resolved by name like a user build.

use std::path::PathBuf;
use wf_core::{Mod, Weapon};
use wf_engine::{calculate_build, resolve, Build, BuildMod, Catalog, Target};
use wf_import::export::{self, NEEDED};
use wf_import::wiki;

struct Fixtures {
    weapons: Vec<Weapon>,
    mods: Vec<Mod>,
}

impl Catalog for Fixtures {
    fn weapons(&self, name: &str) -> Vec<Weapon> {
        self.weapons.iter().filter(|w| w.name.eq_ignore_ascii_case(name) || w.id.as_str() == name).cloned().collect()
    }
    fn mods(&self, name: &str) -> Vec<Mod> {
        self.mods.iter().filter(|m| m.name.eq_ignore_ascii_case(name) || m.id.as_str() == name).cloned().collect()
    }
}

fn fixtures() -> Fixtures {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../wf-import/tests/fixtures");
    let docs = |f: &str| (format!("{f}!00_fixture"), std::fs::read(dir.join(f)).unwrap());
    let ex = export::ExportBundle::from_documents(&NEEDED.iter().map(|f| (f.to_string(), docs(f))).collect()).unwrap();
    let wiki_file =
        |p: &str| dir.join("wiki").join(format!("{}.lua", p.trim_start_matches("Module:").replace('/', "_")));
    let wk = wiki::WikiBundle::from_documents(
        &wiki::all_pages()
            .iter()
            .map(|p| (p.to_string(), ("1000".to_string(), std::fs::read_to_string(wiki_file(p)).unwrap())))
            .collect(),
    )
    .unwrap();
    let merged = wf_import::merge_all(&ex, &wk);
    Fixtures { weapons: merged.weapons, mods: merged.mods }
}

#[test]
fn picks_the_mod_a_player_would_equip() {
    let f = fixtures();
    let build = Build {
        weapon: "Braton".into(),
        mods: vec![BuildMod::named("Serration", None), BuildMod::named("Point Strike", Some(3))],
        ..Default::default()
    };
    let r = resolve(&f, &build).unwrap();
    // Three Serrations exist (beginner, intermediate, standard); the
    // standard one goes to rank 10 for +165%.
    assert_eq!(r.mods[0].rank, Some(10));
    assert_eq!(r.mods[0].stats[0].value, 1.65);
    assert_eq!(r.mods[1].rank, Some(3));
    assert_eq!(r.mods[1].stats[0].value, 1.0); // 25% per rank
}

#[test]
fn braton_with_serration_point_strike_split_chamber() {
    let f = fixtures();
    let build = Build {
        weapon: "Braton".into(),
        mods: vec![
            BuildMod::named("Serration", None),
            BuildMod::named("Point Strike", None),
            BuildMod::named("Split Chamber", None),
        ],
        ..Default::default()
    };
    let r = calculate_build(&f, &build, &Target::default()).unwrap();
    // Braton: 7.92 / 7.92 / 8.16 (24). Each rounds to 11/32 of 24 = 8.25.
    assert_eq!(r.modded.base_damage, 24.0);
    for v in r.modded.quantized.values() {
        assert!((v - 8.25).abs() < 1e-9, "{:?}", r.modded.quantized);
    }
    assert!((r.modded.multishot - 1.9).abs() < 1e-9);
    assert!((r.modded.arsenal_total - 24.75 * 2.65 * 1.9).abs() < 1e-9);
    let braton = f.weapons("Braton").remove(0);
    let cc = braton.attacks[0].crit_chance.as_ref().unwrap().value;
    assert!((r.modded.crit_chance - cc * 2.5).abs() < 1e-9);
    assert!(r.unused.is_empty() && r.inactive.is_empty(), "{:?} {:?}", r.unused, r.inactive);
}

#[test]
fn incarnon_attack_and_bad_names() {
    let f = fixtures();
    let b = Build { weapon: "Braton".into(), incarnon: true, ..Default::default() };
    let r = resolve(&f, &b).unwrap();
    assert_eq!(r.attack().form, wf_core::AttackForm::Incarnon);
    let b = Build { weapon: "Bratonn".into(), ..Default::default() };
    assert!(resolve(&f, &b).is_err());
    let b = Build { weapon: "Braton".into(), mods: vec![BuildMod::named("Serrashun", None)], ..Default::default() };
    assert!(resolve(&f, &b).unwrap_err().contains("Serrashun"));
}
