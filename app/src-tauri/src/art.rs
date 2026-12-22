//! Pictures and card data for mods, arcanes, weapons and Warframes.
//!
//! The wiki's data modules name each item's picture (`Icon` / `Image`); the
//! records are already in `source_records` with their module revision. A
//! picture is downloaded once from the wiki into `art/` next to the
//! database and served from disk after that.

use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use wf_core::{Mod, Polarity};
use wf_mcp::tools;
use wf_opt::capacity::{self, Cost};
use wf_store::Store;

pub const FILE_URL: &str = "https://wiki.warframe.com/w/Special:FilePath/";
/// Weapon capacity with an Orokin Catalyst (`capacity.catalyst`).
const CAPACITY: i32 = 60;
const SLOTS: usize = 8;

/// Pictures that failed to download this session, so they aren't retried
/// on every render.
#[derive(Default)]
pub struct Failed(pub Mutex<HashSet<String>>);

/// `art/` next to the database, as an absolute path without `..` (the
/// asset protocol's scope compares plain paths).
pub fn dir(db: &Path) -> PathBuf {
    let parent = db.parent().unwrap_or(Path::new("."));
    parent.canonicalize().unwrap_or_else(|_| parent.to_path_buf()).join("art")
}

/// The wiki's picture for an item and the module revision naming it.
/// Mods: `Icon` is the art alone (`Image` is the whole card). Others:
/// `Image` is full size (`Icon` a small thumbnail).
pub fn file_for(store: &Store, name: &str) -> Option<(String, String)> {
    let mut q = store
        .conn()
        .prepare("SELECT document, raw_json FROM source_records WHERE source = 'wiki' AND key = ?1 COLLATE NOCASE")
        .ok()?;
    let rows: Vec<(String, String)> = q.query_map([name], |r| Ok((r.get(0)?, r.get(1)?))).ok()?.flatten().collect();
    for (doc, raw) in rows {
        let Ok(v) = serde_json::from_str::<Value>(&raw) else { continue };
        let keys: &[&str] = if doc.starts_with("Module:Mods/") { &["Icon", "Image"] } else { &["Image", "Icon"] };
        for k in keys {
            if let Some(f) = v.get(*k).and_then(Value::as_str).filter(|f| !f.trim().is_empty()) {
                return Some((f.trim().to_string(), doc));
            }
        }
    }
    None
}

fn encode(file: &str) -> String {
    let mut out = String::new();
    for b in file.replace(' ', "_").bytes() {
        if b.is_ascii_alphanumeric() || b"-_.()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The cached copy of a wiki file, downloading it the first time.
pub fn local(dir: &Path, file: &str) -> Result<PathBuf, String> {
    let safe: String = file.chars().map(|c| if matches!(c, '/' | '\\' | ':') { '_' } else { c }).collect();
    let path = dir.join(safe);
    if path.exists() {
        return Ok(path);
    }
    std::fs::create_dir_all(dir).map_err(tools::err)?;
    let resp = ureq::get(&format!("{FILE_URL}{}", encode(file)))
        .set("User-Agent", "dummythicc-local/0.1")
        .timeout(Duration::from_secs(20))
        .call()
        .map_err(|e| format!("downloading {file}: {e}"))?;
    if !resp.content_type().starts_with("image/") {
        return Err(format!("{file}: the wiki sent {}, not an image", resp.content_type()));
    }
    let mut bytes = Vec::new();
    resp.into_reader().take(16 << 20).read_to_end(&mut bytes).map_err(tools::err)?;
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, &bytes).map_err(tools::err)?;
    std::fs::rename(&tmp, &path).map_err(tools::err)?;
    Ok(path)
}

/// Path of an item's picture on disk, or null when the wiki names none.
pub fn art(store: &Store, db: &Path, failed: &Failed, name: &str) -> Result<Value, String> {
    let Some((file, doc)) = file_for(store, name) else { return Ok(Value::Null) };
    if failed.0.lock().map(|f| f.contains(&file)).unwrap_or(false) {
        return Ok(Value::Null);
    }
    match local(&dir(db), &file) {
        Ok(p) => Ok(json!({"path": p.display().to_string(), "file": file, "source": doc})),
        Err(e) => {
            if let Ok(mut f) = failed.0.lock() {
                f.insert(file);
            }
            Err(e)
        }
    }
}

/// `<DT_FIRE_COLOR>Heat` → `Heat`; `\r\n` → `\n`.
fn clean(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => tag = false,
            '\r' => {}
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn find_mod(store: &Store, name: &str) -> Option<Mod> {
    if name.trim().is_empty() {
        return None;
    }
    let mut list = store.mods_named(name).ok()?;
    // Same name, several mods (Beginner, Intermediate, full): the full one.
    let i = list
        .iter()
        .enumerate()
        .filter(|(_, m)| m.name.eq_ignore_ascii_case(name))
        .max_by_key(|(_, m)| m.max_rank.value)
        .map(|(i, _)| i)
        .unwrap_or(0);
    (!list.is_empty()).then(|| list.swap_remove(i))
}

/// One card: rarity, polarity, rank, drain and the text at that rank.
pub fn card(m: &Mod, rank: Option<u32>) -> Value {
    let max = m.max_rank.value;
    let rank = rank.unwrap_or(max).min(max);
    let text = m
        .ranks
        .iter()
        .find(|r| r.rank == rank)
        .or(m.ranks.last())
        .map(|r| r.raw.iter().map(|l| clean(l)).collect::<Vec<_>>().join("\n"))
        .unwrap_or_default();
    json!({
        "name": m.name, "rarity": m.rarity.value, "polarity": m.polarity.value,
        "rank": rank, "max_rank": max, "base_drain": m.base_drain.value,
        "drain": m.base_drain.value + rank as i32, "text": text,
        "arcane": m.arcane, "set": m.set.as_ref().map(|s| json!({"size": s.size, "bonus": s.bonus})),
    })
}

fn entry(v: &Value) -> (String, Option<u32>) {
    // A build lists mods as names or as {"mod", "rank"}.
    let name = v
        .as_str()
        .or_else(|| v.get("mod").or_else(|| v.get("name")).and_then(Value::as_str))
        .unwrap_or_default()
        .to_string();
    let rank = v.get("rank").and_then(Value::as_u64).map(|r| r as u32);
    (name, rank)
}

fn cards(store: &Store, list: Option<&Value>) -> Vec<Value> {
    let Some(a) = list.and_then(Value::as_array) else { return Vec::new() };
    a.iter()
        .map(|e| {
            let (name, rank) = entry(e);
            find_mod(store, &name).map(|m| card(&m, rank)).unwrap_or_else(|| json!({"name": name, "missing": true}))
        })
        .collect()
}

/// Weapon mods as cards, with capacity: the fewest Forma that fit them in
/// 60 with the weapon's own polarities, as the optimizer fits them.
pub fn board(store: &Store, build: &Value) -> Result<Value, String> {
    let mods = cards(store, build.get("mods"));
    let arcanes = cards(store, build.get("arcanes"));
    let weapon = build.get("weapon").and_then(Value::as_str).unwrap_or_default();
    let w = store.weapons_named(weapon).map_err(tools::err)?.into_iter().find(|w| w.name.eq_ignore_ascii_case(weapon));
    let innate: Vec<Polarity> = w.as_ref().map(|w| w.polarities.value.clone()).unwrap_or_default();
    let costs: Option<Vec<Cost>> = mods
        .iter()
        .map(|c| {
            let drain = c["drain"].as_i64()? as i32;
            let pol: Polarity = serde_json::from_value(c["polarity"].clone()).ok()?;
            Some(Cost::new(drain, &pol))
        })
        .collect();
    let fit = costs.and_then(|c| capacity::fit(&c, None, &innate, None, SLOTS, CAPACITY, None));
    let frame = build.get("frame").map(|f| {
        json!({
            "warframe": f.get("warframe"),
            "mods": cards(store, f.get("mods")),
            "arcanes": cards(store, f.get("arcanes")),
        })
    });
    let companion = build.get("companion").map(|c| {
        json!({
            "name": c.get("name"),
            "weapon": c.get("weapon"),
            "mods": cards(store, c.get("mods")),
            "precepts": cards(store, c.get("precepts")),
        })
    });
    let loadout = build.get("loadout").and_then(Value::as_object).map(|l| {
        l.iter()
            .filter(|(_, w)| w.is_object())
            .map(|(slot, w)| (slot.clone(), board(store, w).unwrap_or_else(|e| json!({"error": e}))))
            .collect::<serde_json::Map<_, _>>()
    });
    Ok(json!({
        "mods": mods, "arcanes": arcanes, "innate": innate,
        "fit": fit, "capacity": CAPACITY, "slots": SLOTS, "frame": frame,
        "companion": companion, "loadout": loadout,
    }))
}

/// What the palette previews for a mod or arcane: its max-rank card and the
/// saved builds that use it.
pub fn preview(store: &Store, name: &str) -> Result<Value, String> {
    let Some(m) = find_mod(store, name) else { return Ok(Value::Null) };
    let lower = m.name.to_ascii_lowercase();
    let used: Vec<String> = store
        .saved_builds()
        .map_err(tools::err)?
        .into_iter()
        .filter(|b| b.build.to_string().to_ascii_lowercase().contains(&format!("\"{lower}\"")))
        .map(|b| b.name)
        .collect();
    let mut v = card(&m, None);
    v["fits"] = json!(m.wiki_type.or(m.compat_name));
    v["used_by"] = json!(used);
    Ok(v)
}
