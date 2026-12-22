//! End-to-end import tests against trimmed real data (tests/fixtures):
//! fetch -> parse -> merge -> SQLite -> read back, plus the
//! "re-sync only when hashes change" behaviour.

use anyhow::{bail, Result};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use wf_core::*;
use wf_import::export::{self, NEEDED};
use wf_import::wiki;
use wf_import::{sync, Fetcher, SyncOptions, SyncOutcome};
use wf_store::Store;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn wiki_file(page: &str) -> PathBuf {
    fixtures().join("wiki").join(wiki::fixture_file(page))
}

/// Serves fixtures at the real URLs and records every request.
struct FakeFetcher {
    export_hashes: BTreeMap<String, String>,
    wiki_revs: BTreeMap<String, String>,
    requests: RefCell<Vec<String>>,
}

impl FakeFetcher {
    fn new() -> Self {
        let export_hashes = NEEDED.iter().map(|f| (f.to_string(), "00_fixtureA".to_string())).collect();
        let wiki_revs = wiki::all_pages().iter().map(|p| (p.to_string(), "1000".to_string())).collect();
        FakeFetcher { export_hashes, wiki_revs, requests: RefCell::new(vec![]) }
    }

    fn take_requests(&self) -> Vec<String> {
        std::mem::take(&mut *self.requests.borrow_mut())
    }
}

impl Fetcher for FakeFetcher {
    fn get(&self, url: &str) -> Result<Vec<u8>> {
        self.requests.borrow_mut().push(url.to_string());
        if url == export::INDEX_URL {
            let mut text = String::from("ExportRegions_en.json!00_unrelated\n");
            for (f, h) in &self.export_hashes {
                text.push_str(&format!("{f}!{h}\n"));
            }
            let mut out = Vec::new();
            lzma_rs::lzma_compress(&mut std::io::Cursor::new(text.into_bytes()), &mut out)?;
            return Ok(out);
        }
        if let Some(rest) = url.strip_prefix(export::MANIFEST_BASE) {
            let (file, hash) = rest.split_once('!').unwrap();
            assert_eq!(self.export_hashes.get(file), Some(&hash.to_string()), "requested a stale hash");
            return Ok(std::fs::read(fixtures().join(file))?);
        }
        if url.starts_with(wiki::API) {
            let pages: Vec<serde_json::Value> = self
                .wiki_revs
                .iter()
                .filter(|(p, _)| url.contains(&wf_import::fetch::encode(p)))
                .map(|(p, rev)| {
                    let mut r = serde_json::json!({ "revid": rev.parse::<i64>().unwrap() });
                    if url.contains("rvslots=main") {
                        let content = std::fs::read_to_string(wiki_file(p)).unwrap();
                        r["slots"] = serde_json::json!({ "main": { "content": content } });
                    }
                    serde_json::json!({ "title": p, "revisions": [r] })
                })
                .collect();
            return Ok(serde_json::to_vec(&serde_json::json!({ "query": { "pages": pages } }))?);
        }
        bail!("unexpected URL {url}")
    }
}

fn imported(o: SyncOutcome) -> wf_import::ImportReport {
    match o {
        SyncOutcome::Imported(r) => r,
        SyncOutcome::UpToDate { .. } => panic!("expected an import"),
    }
}

fn synced() -> (Store, FakeFetcher) {
    let mut store = Store::open_in_memory().unwrap();
    let f = FakeFetcher::new();
    imported(sync(&mut store, &f, SyncOptions::default()).unwrap());
    (store, f)
}

fn one_weapon(store: &Store, name: &str) -> Weapon {
    let mut v = store.weapons_named(name).unwrap();
    assert_eq!(v.len(), 1, "{name}");
    v.pop().unwrap()
}

fn max_rank_mod(store: &Store, id: &str) -> Mod {
    store.mod_by_id(&ItemId::new(id)).unwrap().unwrap_or_else(|| panic!("no mod {id}"))
}

fn dmg(pairs: &[(DamageType, f64)]) -> DamageMap {
    pairs.iter().cloned().collect()
}

fn v<T: Copy>(s: &Option<Sourced<T>>) -> T {
    s.as_ref().expect("value present").value
}

// ---- re-sync behaviour ------------------------------------------------------

#[test]
fn resync_only_when_export_hashes_change() {
    let mut store = Store::open_in_memory().unwrap();
    let mut f = FakeFetcher::new();

    let r = imported(sync(&mut store, &f, SyncOptions::default()).unwrap());
    assert_eq!(r.data_version.id, 1);
    assert_eq!(r.changed_export.len(), export::NEEDED.len());
    assert_eq!(r.downloaded.len(), export::NEEDED.len() + wiki::all_pages().len());
    f.take_requests();

    // Same hashes: one index request, nothing else.
    match sync(&mut store, &f, SyncOptions::default()).unwrap() {
        SyncOutcome::UpToDate { data_version } => assert_eq!(data_version, Some(1)),
        _ => panic!("should be up to date"),
    }
    assert_eq!(f.take_requests(), vec![export::INDEX_URL.to_string()]);

    // One manifest changes: only that one is downloaded; the rest come from cache.
    f.export_hashes.insert(export::UPGRADES.into(), "00_fixtureB".into());
    let r = imported(sync(&mut store, &f, SyncOptions::default()).unwrap());
    assert_eq!(r.data_version.id, 2);
    assert_eq!(r.changed_export, vec![export::UPGRADES.to_string()]);
    assert_eq!(r.changed_wiki, Vec::<String>::new());
    assert_eq!(r.downloaded, vec![format!("{}!00_fixtureB", export::UPGRADES)]);
    let reqs = f.take_requests();
    assert!(!reqs.iter().any(|u| u.contains("rvslots=main")), "no wiki page should be re-downloaded: {reqs:?}");
    assert_eq!(store.counts().unwrap().weapons, 9, "merged layer replaced, not appended");

    // A new wiki revision alone is ignored by default, picked up with refresh_wiki.
    f.wiki_revs.insert(wiki::MODS_PAGE.into(), "1001".into());
    assert!(matches!(sync(&mut store, &f, SyncOptions::default()).unwrap(), SyncOutcome::UpToDate { .. }));
    let r = imported(sync(&mut store, &f, SyncOptions { refresh_wiki: true, force: false }).unwrap());
    assert_eq!(r.changed_wiki, vec![wiki::MODS_PAGE.to_string()]);
    assert_eq!(r.downloaded, vec![format!("{}@1001", wiki::MODS_PAGE)]);
    let dv = store.latest_data_version().unwrap().unwrap();
    assert_eq!(dv.wiki_revisions[wiki::MODS_PAGE], "1001");
    let raw: i64 = store
        .conn()
        .query_row("SELECT COUNT(*) FROM source_records WHERE document = 'Module:Mods/data@1001'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(raw, 8, "raw wiki mod entries carry the new revision");
}

#[test]
fn merged_records_round_trip_through_sqlite() {
    let (store, _) = synced();
    // Rebuild the same merge in memory and compare with what the store returns.
    let docs = |f: &str| (format!("{f}!00_fixtureA"), std::fs::read(fixtures().join(f)).unwrap());
    let ex = export::ExportBundle::from_documents(&NEEDED.iter().map(|f| (f.to_string(), docs(f))).collect()).unwrap();
    let wk = wiki::WikiBundle::from_documents(
        &wiki::all_pages()
            .iter()
            .map(|p| (p.to_string(), ("1000".to_string(), std::fs::read_to_string(wiki_file(p)).unwrap())))
            .collect(),
    )
    .unwrap();
    let merged = wf_import::merge_all(&ex, &wk);
    assert_eq!(merged.weapons.len(), 9);
    for w in &merged.weapons {
        assert_eq!(store.weapon(&w.id).unwrap().as_ref(), Some(w), "{}", w.name);
    }
    for m in &merged.mods {
        assert_eq!(store.mod_by_id(&m.id).unwrap().as_ref(), Some(m), "{}", m.name);
    }
    for f in &merged.warframes {
        assert_eq!(store.warframe(&f.id).unwrap().as_ref(), Some(f), "{}", f.name);
    }
    assert_eq!(merged.enemies.len(), 23);
    for e in &merged.enemies {
        assert_eq!(store.enemy(&e.id).unwrap().as_ref(), Some(e), "{}", e.name);
    }
    assert_eq!(merged.companions.len(), 5);
    for c in &merged.companions {
        assert_eq!(store.companion(&c.id).unwrap().as_ref(), Some(c), "{}", c.name);
    }
}

/// Companions merge the export's ExportSentinels with Module:Companions/data;
/// hounds only come from the wiki and have no body stats of their own.
#[test]
fn companions() {
    let (store, _) = synced();
    let a = store.companions_named("Adarza Kavat").unwrap().pop().unwrap();
    assert_eq!(a.kind, CompanionKind::Kavat);
    assert_eq!(a.claws.as_deref(), Some("Adarza Claws"));
    assert_eq!(a.compat_tags, vec!["KAVAT_MOD".to_string()]);
    assert_eq!((v(&a.health), v(&a.armor)), (310.0, 300.0));
    // The export says 270 shield, the wiki 230: logged, export kept.
    let sh = a.shield.as_ref().unwrap();
    assert_eq!((sh.value, sh.source), (270.0, SourceKind::PublicExport));
    let c = store.conflicts(&a.id).unwrap();
    assert!(c.iter().any(|c| c.field == "shield"), "{c:?}");
    let carrier = store.companions_named("Carrier Prime").unwrap().pop().unwrap();
    assert_eq!(carrier.kind, CompanionKind::Sentinel);
    assert!(carrier.kind.robotic() && carrier.claws.is_none());
    let dorma = store.companions_named("Dorma Hound").unwrap().pop().unwrap();
    assert_eq!(dorma.kind, CompanionKind::Hound);
    assert!(dorma.health.is_none());
    assert_eq!(store.counts().unwrap().companions, 5);
}

/// Condition Overload (Mechanic) rows land on the right attacks, with the
/// page as their source; unlisted attacks keep the default.
#[test]
fn condition_overload_behaviour_per_attack() {
    let (store, _) = synced();
    let attack = |w: &str, a: &str| {
        let w = one_weapon(&store, w);
        w.attacks.iter().find(|x| x.name == a).unwrap_or_else(|| panic!("{a}")).clone()
    };
    let arca = attack("Arca Plasmor", "Normal Attack");
    let co = arca.co.as_ref().expect("listed");
    assert_eq!(co.source, SourceKind::Wiki);
    assert_eq!((co.value.behavior, co.value.ratio, co.value.direct_target_only), (CoBehavior::Multiplying, 1.0, false));

    let paris = attack("Paris", "Charged Shot").co_bonus();
    assert_eq!((paris.behavior, paris.ratio), (CoBehavior::Adding, 0.5));
    assert!(paris.note.unwrap().contains("uncharged"));
    let paris_inc = attack("Paris", "Incarnon Form Charged Shot").co_bonus();
    assert_eq!(paris_inc.behavior, CoBehavior::Multiplying);

    // Braton's Incarnon explosion: only the enemy the bullet hit, at 95%.
    let aoe = attack("Braton", "Incarnon Form AoE").co_bonus();
    assert_eq!(aoe.behavior, CoBehavior::Adding);
    assert!((aoe.ratio - 0.95).abs() < 1e-12);
    assert!(aoe.direct_target_only);
    assert_eq!(attack("Furis", "Incarnon Form").co_bonus().behavior, CoBehavior::Adding);

    // Unlisted: direct hits add at 100%, explosions get nothing.
    let braton = attack("Braton", "Normal Attack");
    assert!(braton.co.is_none());
    assert_eq!((braton.co_bonus().behavior, braton.co_bonus().ratio), (CoBehavior::Adding, 1.0));
    assert_eq!(attack("Akarius", "Rocket Detonation").co_bonus().behavior, CoBehavior::None);
}

/// Arcanes come from the export's relic/arcane manifest (stats per rank)
/// with the wiki's Type for what they are equipped on.
#[test]
fn arcanes_import_like_mods() {
    let (store, _) = synced();
    let one = |n: &str| {
        let v = store.mods_named(n).unwrap();
        assert_eq!(v.len(), 1, "{n}");
        v.into_iter().next().unwrap()
    };
    let enervate = one("Secondary Enervate");
    assert_eq!(enervate.arcane.as_deref(), Some("Secondary"));
    assert_eq!(enervate.mod_type.as_deref(), Some("ARCANE"));
    assert_eq!(enervate.ranks.len(), 6);
    let s = &enervate.ranks[5].stats[0];
    assert_eq!((s.stat.clone(), s.value, s.condition.as_deref()), (Stat::CritChance, 0.1, Some("On Hit")));
    assert!(s.qualifier.as_deref().unwrap().contains("Resets after 6 Big Critical Hit"));

    let velocity = one("Arcane Velocity");
    assert_eq!(velocity.arcane.as_deref(), Some("Warframe"));
    let s = &velocity.ranks[5].stats[0];
    assert_eq!((s.stat.clone(), s.value, s.chance), (Stat::FireRate, 1.2, Some(0.9)));
    assert_eq!(velocity.ranks[0].stats[0].value, 0.2);

    let flare = one("Cascadia Flare");
    assert_eq!(flare.ranks[5].stats[0].condition.as_deref(), Some("On Heat Status Effect"));
    assert!(store.mods_named("Requiem Eterna Relic").unwrap().is_empty(), "relics are not arcanes");
    // Ordinary mods are not arcanes.
    assert!(store.mods_named("Serration").unwrap().iter().all(|m| m.arcane.is_none()));
}

#[test]
fn heavy_gunner() {
    let (store, _) = synced();
    let found = store.enemies_named("Heavy Gunner").unwrap();
    assert_eq!(found.len(), 1);
    let e = &found[0];
    assert_eq!(e.id.as_str(), "/Lotus/Types/Enemies/Grineer/AIWeek/MinigunBombard");
    assert_eq!(e.faction, "Grineer");
    assert_eq!((e.health.value, v(&e.armor), e.base_level.value), (300.0, 500.0, 8.0));
    assert_eq!(e.health.source, SourceKind::Wiki);
    assert!(e.shield.is_none());
    assert_eq!(e.head_multiplier(), Some(3.0));
    let shot = &e.attacks[0];
    assert!((shot.damage[&DamageType::Impact] - 6.0).abs() < 1e-9);
    assert_eq!(e.weapons, ["Gorgon", "Sheev"]);
    assert_eq!(store.enemies_in_faction("grineer").unwrap().len(), 9);
    assert_eq!(store.counts().unwrap().enemies, 23);
    // Other factions come from their own modules; blank weapon names drop.
    let charger = &store.enemies_named("Charger").unwrap()[0];
    assert_eq!(charger.faction, "Infested");
    assert!(charger.weapons.is_empty());
    assert_eq!(charger.attacks[0].damage[&DamageType::Impact], 25.0);
}

// ---- known weapons ------------------------------------------------------------

#[test]
fn braton() {
    let (store, _) = synced();
    let w = one_weapon(&store, "Braton");
    assert_eq!(w.id.as_str(), "/Lotus/Weapons/Tenno/Rifle/Rifle");
    assert_eq!(w.slot.value, WeaponSlot::Primary);
    assert_eq!(w.trigger.as_ref().unwrap().value, TriggerType::Auto);
    assert_eq!((v(&w.magazine), v(&w.reload_time), v(&w.disposition)), (45.0, 2.0, 1.2));
    assert_eq!(w.magazine.as_ref().unwrap().source, SourceKind::PublicExport);
    assert_eq!((v(&w.ammo_max), v(&w.ammo_pickup)), (540.0, 80.0));
    assert_eq!(w.exilus_polarity.as_ref().unwrap().value, Polarity::Naramon);

    let a = &w.attacks[0];
    assert_eq!(
        a.damage.value,
        dmg(&[(DamageType::Impact, 7.92), (DamageType::Puncture, 7.92), (DamageType::Slash, 8.16)])
    );
    assert_eq!(total_damage(&a.damage), 24.0);
    assert_eq!((v(&a.crit_chance), v(&a.crit_multiplier), v(&a.status_chance)), (0.12, 1.6, 0.06));
    assert_eq!((v(&a.fire_rate), v(&a.multishot)), (8.75, 1.0));
    assert_eq!(a.shot_type.as_ref().unwrap().value, ShotType::HitScan);

    // Incarnon form and its AoE.
    assert!(w.has_incarnon());
    assert_eq!(w.attacks.len(), 3);
    let inc = &w.attacks[1];
    assert_eq!(inc.form, AttackForm::Incarnon);
    assert_eq!(
        inc.damage.value,
        dmg(&[(DamageType::Impact, 20.0), (DamageType::Puncture, 2.0), (DamageType::Slash, 28.0)])
    );
    assert_eq!((v(&inc.crit_chance), v(&inc.crit_multiplier), v(&inc.fire_rate)), (0.3, 3.0, 5.0));
    let aoe = &w.attacks[2];
    assert_eq!(aoe.damage.value, dmg(&[(DamageType::Heat, 50.0)]));
    assert_eq!(aoe.falloff.as_ref().unwrap().value, Falloff { start: 0.0, end: 3.0, reduction: 0.1 });

    // The export and the wiki agree on Braton: no conflicts.
    assert!(store.conflicts(&w.id).unwrap().is_empty());
    let prov = store.provenance(&w.id).unwrap();
    let mag = prov.iter().find(|p| p.field == "magazine").unwrap();
    assert_eq!(mag.chosen.locator, "ExportWeapons_en.json!00_fixtureA");
}

#[test]
fn hek_damage_is_per_pellet() {
    let (store, _) = synced();
    let a = &one_weapon(&store, "Hek").attacks[0];
    assert_eq!(v(&a.multishot), 7.0);
    assert_eq!(
        a.damage.value,
        dmg(&[(DamageType::Impact, 11.25), (DamageType::Puncture, 48.75), (DamageType::Slash, 15.0)])
    );
}

#[test]
fn dex_pixia_exalted_regen_and_logged_conflict() {
    let (store, _) = synced();
    let w = one_weapon(&store, "Dex Pixia");
    assert_eq!(w.slot.value, WeaponSlot::Exalted);
    assert_eq!(w.reload_style.value, ReloadStyle::Regen { rate: Some(50.0), delay: Some(0.25) });
    assert_eq!(v(&w.magazine), 60.0);
    // Attack stats come from the wiki (160); the export's 50 is a logged conflict.
    let a = &w.attacks[0];
    assert_eq!(total_damage(&a.damage), 160.0);
    assert_eq!(a.damage.source, SourceKind::Wiki);
    let c = store.conflicts(&w.id).unwrap();
    let dc = c.iter().find(|c| c.field == "attacks[0].damage").expect("damage conflict logged");
    assert_eq!(dc.resolution, SourceKind::Wiki);
    assert!(dc.values.iter().any(|(s, v)| s.kind == SourceKind::PublicExport && v["Slash"] == 40.0));
}

#[test]
fn akarius_impact_and_explosion_are_separate_attacks() {
    let (store, _) = synced();
    let w = one_weapon(&store, "Akarius");
    assert_eq!(w.attacks[0].damage.value, dmg(&[(DamageType::Impact, 68.0)]));
    assert_eq!(w.attacks[1].damage.value, dmg(&[(DamageType::Blast, 419.0)]));
    assert_eq!(w.attacks[1].shot_type.as_ref().unwrap().value, ShotType::AoE);
}

#[test]
fn furis_incarnon() {
    let (store, _) = synced();
    let w = one_weapon(&store, "Furis");
    assert_eq!(w.slot.value, WeaponSlot::Secondary);
    assert_eq!(
        w.attacks[0].damage.value,
        dmg(&[(DamageType::Impact, 3.0), (DamageType::Puncture, 14.0), (DamageType::Slash, 3.0)])
    );
    let inc = w.attacks.iter().find(|a| a.form == AttackForm::Incarnon).unwrap();
    assert_eq!(inc.damage.value, dmg(&[(DamageType::Heat, 100.0)]));
    assert_eq!(
        (v(&inc.crit_chance), v(&inc.crit_multiplier), v(&inc.status_chance), v(&inc.fire_rate)),
        (0.26, 3.4, 0.24, 12.0)
    );
}

// ---- known mods ---------------------------------------------------------------

#[test]
fn serration_ranks() {
    let (store, _) = synced();
    let m = max_rank_mod(&store, "/Lotus/Upgrades/Mods/Rifle/WeaponDamageAmountMod");
    assert_eq!(m.name, "Serration");
    assert_eq!((m.polarity.value.clone(), m.rarity.value.clone()), (Polarity::Madurai, Rarity::Uncommon));
    assert_eq!((m.base_drain.value, m.max_rank.value), (4, 10));
    assert_eq!(m.ranks.len(), 11);
    for r in &m.ranks {
        let s = &r.stats[0];
        assert_eq!(s.stat, Stat::Damage);
        assert!((s.value - 0.15 * (r.rank + 1) as f64).abs() < 1e-9, "rank {}: {}", r.rank, s.value);
    }
    assert_eq!(m.max_rank_stats().unwrap().stats[0].value, 1.65);
    // The export also lists beginner/intermediate Serrations under the same name.
    assert_eq!(store.mods_named("Serration").unwrap().len(), 3);
}

#[test]
fn hornet_strike_max_rank() {
    let (store, _) = synced();
    let m = max_rank_mod(&store, "/Lotus/Upgrades/Mods/Pistol/WeaponDamageAmountMod");
    assert_eq!(m.name, "Hornet Strike");
    let top = m.max_rank_stats().unwrap();
    assert_eq!((top.rank, top.stats[0].stat.clone(), top.stats[0].value), (10, Stat::Damage, 2.2));
}

#[test]
fn hells_chamber_and_galvanized_hell_conflict() {
    let (store, _) = synced();
    let hc = max_rank_mod(&store, "/Lotus/Upgrades/Mods/Shotgun/WeaponFireIterationsMod");
    let gh = max_rank_mod(&store, "/Lotus/Upgrades/Mods/Shotgun/WeaponFireIterationsSPMod");
    assert_eq!(hc.name, "Hell's Chamber");
    assert_eq!(gh.name, "Galvanized Hell");
    assert!(hc.conflict_group.is_some());
    assert_eq!(hc.conflict_group, gh.conflict_group);
    assert!(gh.incompatible.contains(&hc.id));
    assert_eq!(hc.max_rank_stats().unwrap().stats[0].value, 1.2);

    // Galvanized Hell: base multishot plus a conditional, stacking bonus.
    let top = gh.max_rank_stats().unwrap();
    assert_eq!(top.stats.len(), 2);
    assert_eq!(
        (top.stats[0].stat.clone(), top.stats[0].value, top.stats[0].condition.clone()),
        (Stat::Multishot, 1.1, None)
    );
    let on_kill = &top.stats[1];
    assert_eq!((on_kill.stat.clone(), on_kill.value), (Stat::Multishot, 0.3));
    assert_eq!(on_kill.condition.as_deref(), Some("On Kill"));
    assert_eq!(on_kill.qualifier.as_deref(), Some("for 20s. Stacks up to 4x."));
    // Unrelated mods stay ungrouped.
    let ps = max_rank_mod(&store, "/Lotus/Upgrades/Mods/Rifle/WeaponCritChanceMod");
    assert_ne!(ps.conflict_group, hc.conflict_group);
}

#[test]
fn galvanized_shot_and_set_mod() {
    let (store, _) = synced();
    let gs = max_rank_mod(&store, "/Lotus/Upgrades/Mods/Pistol/WeaponStatusChanceSPMod");
    let top = gs.max_rank_stats().unwrap();
    assert_eq!(top.stats[0].stat, Stat::StatusChance);
    assert_eq!(top.stats[1].stat, Stat::DirectDamage);
    assert_eq!(top.stats[1].condition.as_deref(), Some("On Kill"));

    let augur = store.mods_named("Augur Message").unwrap().pop().unwrap();
    let set = augur.set.clone().expect("set mod");
    assert_eq!(set.id.as_str(), "/Lotus/Upgrades/Mods/Sets/Augur/AugurSetMod");
    assert_eq!(augur.max_rank_stats().unwrap().stats[0].stat, Stat::AbilityDuration);
}

// ---- known warframes ----------------------------------------------------------

#[test]
fn nova() {
    let (store, _) = synced();
    let f = store.warframes_named("Nova").unwrap().pop().unwrap();
    assert_eq!(f.id.as_str(), "/Lotus/Powersuits/AntiMatter/Anti");
    assert_eq!(f.kind, FrameKind::Warframe);
    assert_eq!((f.health.value, f.shield.value, f.armor.value, f.energy.value), (270.0, 180.0, 105.0, 175.0));
    assert_eq!(f.aura_polarity.as_ref().unwrap().value, Polarity::Naramon);
    assert_eq!(f.polarities.value, vec![Polarity::Madurai, Polarity::Madurai]);
    let names: Vec<&str> = f.abilities.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Null Star", "Antimatter Drop", "Wormhole", "Molecular Prime"]);
    assert!(f.abilities[0].id.is_some());
    let passive = f.passive.unwrap();
    assert_eq!(passive.source, SourceKind::Wiki);
    assert!(passive.value.contains("15%"));
    assert!(store.conflicts(&f.id).unwrap().is_empty());
}

// ---- live sources (network) ---------------------------------------------------

/// Runs against the real Public Export and wiki. `cargo test -- --ignored`.
#[test]
#[ignore]
fn live_sync() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path().join("live.db")).unwrap();
    let r = imported(sync(&mut store, &wf_import::HttpFetcher::new(), SyncOptions::default()).unwrap());
    assert!(r.counts.weapons > 800 && r.counts.mods > 1500 && r.counts.warframes > 100, "{:?}", r.counts);
    let braton = one_weapon(&store, "Braton");
    assert_eq!(braton.slot.value, WeaponSlot::Primary);
    assert!(braton.has_incarnon());
    let m = store.mod_by_id(&ItemId::new("/Lotus/Upgrades/Mods/Rifle/WeaponDamageAmountMod")).unwrap().unwrap();
    assert_eq!(m.max_rank_stats().unwrap().stats[0].value, 1.65);
    assert!(matches!(
        sync(&mut store, &wf_import::HttpFetcher::new(), SyncOptions::default()).unwrap(),
        SyncOutcome::UpToDate { .. }
    ));
}
