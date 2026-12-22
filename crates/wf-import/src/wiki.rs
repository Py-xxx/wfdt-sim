//! WARFRAME wiki Lua data modules. Each module is evaluated in a sandboxed
//! Lua (no io/os/require, memory-capped) and its table converted to JSON.

use anyhow::{anyhow, bail, Context, Result};
use mlua::{Lua, LuaOptions, StdLib, Value as LuaValue};
use serde_json::{Map, Number, Value};
use std::collections::BTreeMap;

pub const API: &str = "https://wiki.warframe.com/api.php";

pub const WEAPON_PAGES: [&str; 8] = [
    "Module:Weapons/data/primary",
    "Module:Weapons/data/secondary",
    "Module:Weapons/data/melee",
    "Module:Weapons/data/archwing",
    "Module:Weapons/data/companion",
    "Module:Weapons/data/railjack",
    "Module:Weapons/data/modular",
    "Module:Weapons/data/misc",
];
pub const MODS_PAGE: &str = "Module:Mods/data";
pub const WARFRAMES_PAGE: &str = "Module:Warframes/data";
pub const ARCANES_PAGE: &str = "Module:Arcane/data";
pub const COMPANIONS_PAGE: &str = "Module:Companions/data";
/// Enemy modules, one per faction: the co-op factions `Module:Enemies/data`
/// itself lists (revision 2830875).
pub const ENEMY_PAGES: [&str; 14] = [
    "Module:Enemies/data/grineer",
    "Module:Enemies/data/corpus",
    "Module:Enemies/data/infestation",
    "Module:Enemies/data/orokin",
    "Module:Enemies/data/sentient",
    "Module:Enemies/data/stalker",
    "Module:Enemies/data/narmer",
    "Module:Enemies/data/themurmur",
    "Module:Enemies/data/techrot",
    "Module:Enemies/data/scaldra",
    "Module:Enemies/data/anarchs",
    "Module:Enemies/data/sumpdazannah",
    "Module:Enemies/data/fornaxdrowners",
    "Module:Enemies/data/unaffiliated",
];

pub fn all_pages() -> Vec<&'static str> {
    let mut v = WEAPON_PAGES.to_vec();
    v.push(MODS_PAGE);
    v.push(WARFRAMES_PAGE);
    v.push(ARCANES_PAGE);
    v.push(COMPANIONS_PAGE);
    v.extend(ENEMY_PAGES);
    v.push(crate::co::CO_PAGE);
    v
}

/// File name of a page's test fixture: `Module:Weapons/data/primary` ->
/// `Weapons_data_primary.lua`; article pages keep their title, `.wiki`.
pub fn fixture_file(page: &str) -> String {
    match page.strip_prefix("Module:") {
        Some(m) => format!("{}.lua", m.replace('/', "_")),
        None => format!("{}.wiki", page.replace('/', "_")),
    }
}

/// Evaluates a data module's source and returns its table as JSON.
pub fn eval_module(name: &str, source: &str) -> Result<Value> {
    let lua = Lua::new_with(StdLib::STRING | StdLib::TABLE | StdLib::MATH, LuaOptions::new())
        .map_err(|e| anyhow!("starting Lua: {e}"))?;
    lua.set_memory_limit(512 * 1024 * 1024).map_err(|e| anyhow!("{e}"))?;
    // The base library is always present; drop the parts that touch files
    // or compile further code.
    let g = lua.globals();
    for f in ["dofile", "loadfile", "load", "loadstring", "collectgarbage"] {
        g.set(f, LuaValue::Nil).map_err(|e| anyhow!("{e}"))?;
    }
    let v: LuaValue = lua.load(source).set_name(name).eval().map_err(|e| anyhow!("evaluating {name}: {e}"))?;
    to_json(&v, 0).with_context(|| format!("converting {name}"))
}

fn to_json(v: &LuaValue, depth: usize) -> Result<Value> {
    if depth > 64 {
        bail!("table nesting too deep");
    }
    Ok(match v {
        LuaValue::Nil => Value::Null,
        LuaValue::Boolean(b) => Value::Bool(*b),
        LuaValue::Integer(i) => Value::Number((*i).into()),
        LuaValue::Number(n) => Number::from_f64(*n).map(Value::Number).unwrap_or(Value::Null),
        LuaValue::String(s) => Value::String(s.to_string_lossy().to_string()),
        LuaValue::Table(t) => {
            let mut pairs = Vec::new();
            for kv in t.clone().pairs::<LuaValue, LuaValue>() {
                let (k, v) = kv.map_err(|e| anyhow!("{e}"))?;
                pairs.push((k, v));
            }
            let n = pairs.len();
            let is_array =
                n > 0 && pairs.iter().all(|(k, _)| matches!(k, LuaValue::Integer(i) if *i >= 1 && (*i as usize) <= n));
            if n == 0 {
                Value::Array(vec![])
            } else if is_array {
                let mut arr = vec![Value::Null; n];
                for (k, v) in &pairs {
                    if let LuaValue::Integer(i) = k {
                        arr[*i as usize - 1] = to_json(v, depth + 1)?;
                    }
                }
                Value::Array(arr)
            } else {
                let mut map = Map::new();
                for (k, v) in &pairs {
                    let key = match k {
                        LuaValue::String(s) => s.to_string_lossy().to_string(),
                        LuaValue::Integer(i) => i.to_string(),
                        LuaValue::Number(n) => n.to_string(),
                        LuaValue::Boolean(b) => b.to_string(),
                        _ => continue,
                    };
                    map.insert(key, to_json(v, depth + 1)?);
                }
                // Lua iteration order is arbitrary; sort for stable output.
                let mut sorted: Vec<_> = map.into_iter().collect();
                sorted.sort_by(|a, b| a.0.cmp(&b.0));
                Value::Object(sorted.into_iter().collect())
            }
        }
        _ => Value::Null,
    })
}

/// URL that lists the current revision id of each page.
pub fn revisions_url(pages: &[&str]) -> String {
    let titles: Vec<String> = pages.iter().map(|p| crate::fetch::encode(p)).collect();
    format!("{API}?action=query&prop=revisions&rvprop=ids&format=json&formatversion=2&titles={}", titles.join("%7C"))
}

/// URL for one page's current content and revision id.
pub fn content_url(page: &str) -> String {
    format!(
        "{API}?action=query&prop=revisions&rvprop=ids%7Ccontent&rvslots=main&format=json&formatversion=2&titles={}",
        crate::fetch::encode(page)
    )
}

/// Page title -> revision id from a revisions response.
pub fn parse_revisions(body: &[u8]) -> Result<BTreeMap<String, String>> {
    let v: Value = serde_json::from_slice(body).context("wiki API response is not JSON")?;
    let pages = v["query"]["pages"].as_array().context("wiki API response has no pages")?;
    let mut out = BTreeMap::new();
    for p in pages {
        let title = p["title"].as_str().unwrap_or_default().to_string();
        if p.get("missing").is_some() {
            bail!("wiki page {title} does not exist");
        }
        let rev = &p["revisions"][0]["revid"];
        let rev = rev.as_i64().map(|r| r.to_string()).with_context(|| format!("no revision for {title}"))?;
        out.insert(title, rev);
    }
    Ok(out)
}

/// (revision id, source text) from a content response.
pub fn parse_content(body: &[u8]) -> Result<(String, String)> {
    let v: Value = serde_json::from_slice(body).context("wiki API response is not JSON")?;
    let page = &v["query"]["pages"][0];
    let rev = &page["revisions"][0];
    let id = rev["revid"].as_i64().context("no revision id")?.to_string();
    let content = rev["slots"]["main"]["content"].as_str().context("no page content")?.to_string();
    Ok((id, content))
}

/// One entry from a wiki data table.
#[derive(Debug, Clone)]
pub struct WikiEntry {
    /// `Module:Weapons/data/primary@2825505`
    pub locator: String,
    /// The table key (usually the display name).
    pub key: String,
    /// Group inside the module (`Warframes`, `Archwings`, `Mods`), if any.
    pub group: Option<String>,
    pub value: Value,
}

/// Evaluated wiki data for one import.
#[derive(Debug, Clone, Default)]
pub struct WikiBundle {
    pub weapons: Vec<WikiEntry>,
    pub mods: Vec<WikiEntry>,
    pub mod_sets: Vec<WikiEntry>,
    pub frames: Vec<WikiEntry>,
    pub arcanes: Vec<WikiEntry>,
    pub enemies: Vec<WikiEntry>,
    pub companions: Vec<WikiEntry>,
    /// Rows of the Condition Overload (Mechanic) attack catalog.
    pub co_rows: Vec<crate::co::CoRow>,
    /// `Condition Overload (Mechanic)@<rev>`
    pub co_locator: String,
}

impl WikiBundle {
    /// `docs` maps page title to (revision id, Lua source).
    pub fn from_documents(docs: &BTreeMap<String, (String, String)>) -> Result<Self> {
        let mut b = WikiBundle::default();
        let entries = |page: &str, group: Option<&str>, table: &Value, out: &mut Vec<WikiEntry>, rev: &str| {
            if let Value::Object(map) = table {
                for (k, v) in map {
                    if v.is_object() {
                        out.push(WikiEntry {
                            locator: format!("{page}@{rev}"),
                            key: k.clone(),
                            group: group.map(str::to_string),
                            value: v.clone(),
                        });
                    }
                }
            }
        };
        for page in WEAPON_PAGES {
            let (rev, src) = docs.get(page).with_context(|| format!("missing wiki page {page}"))?;
            let v = eval_module(page, src)?;
            entries(page, None, &v, &mut b.weapons, rev);
        }
        let (rev, src) = docs.get(MODS_PAGE).with_context(|| format!("missing wiki page {MODS_PAGE}"))?;
        let v = eval_module(MODS_PAGE, src)?;
        entries(MODS_PAGE, Some("Mods"), &v["Mods"], &mut b.mods, rev);
        entries(MODS_PAGE, Some("Sets"), &v["Sets"], &mut b.mod_sets, rev);
        let (rev, src) = docs.get(WARFRAMES_PAGE).with_context(|| format!("missing wiki page {WARFRAMES_PAGE}"))?;
        let v = eval_module(WARFRAMES_PAGE, src)?;
        for group in ["Warframes", "Archwings", "Necramechs"] {
            entries(WARFRAMES_PAGE, Some(group), &v[group], &mut b.frames, rev);
        }
        let (rev, src) = docs.get(ARCANES_PAGE).with_context(|| format!("missing wiki page {ARCANES_PAGE}"))?;
        let v = eval_module(ARCANES_PAGE, src)?;
        entries(ARCANES_PAGE, Some("Arcanes"), &v["Arcanes"], &mut b.arcanes, rev);
        let (rev, src) = docs.get(COMPANIONS_PAGE).with_context(|| format!("missing wiki page {COMPANIONS_PAGE}"))?;
        let v = eval_module(COMPANIONS_PAGE, src)?;
        entries(COMPANIONS_PAGE, Some("Companions"), &v["Companions"], &mut b.companions, rev);
        for page in ENEMY_PAGES {
            let (rev, src) = docs.get(page).with_context(|| format!("missing wiki page {page}"))?;
            let v = eval_module(page, src)?;
            entries(page, None, &v, &mut b.enemies, rev);
        }
        let page = crate::co::CO_PAGE;
        let (rev, src) = docs.get(page).with_context(|| format!("missing wiki page {page}"))?;
        b.co_rows = crate::co::parse_page(src);
        b.co_locator = format!("{page}@{rev}");
        if b.co_rows.is_empty() {
            bail!("{page} has no attack tables; its layout may have changed");
        }
        if b.weapons.is_empty() || b.mods.is_empty() || b.frames.is_empty() || b.enemies.is_empty() {
            bail!("a wiki module had no entries; its layout may have changed");
        }
        Ok(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lua_tables_become_json() {
        let v = eval_module(
            "t",
            r#"return { Braton = { Polarities = {}, Attacks = { { Damage = { Impact = 7.92 }, AttackIndex = 1 } }, Name = "Braton", Conclave = true } }"#,
        )
        .unwrap();
        assert_eq!(v["Braton"]["Attacks"][0]["Damage"]["Impact"], 7.92);
        assert_eq!(v["Braton"]["Attacks"][0]["AttackIndex"], 1);
        assert_eq!(v["Braton"]["Polarities"], Value::Array(vec![]));
        assert_eq!(v["Braton"]["Conclave"], true);
    }

    #[test]
    fn sandbox_has_no_io_or_os() {
        assert!(eval_module("t", "return os.getenv('HOME')").is_err());
        assert!(eval_module("t", "return io.open('/etc/passwd')").is_err());
        assert!(eval_module("t", "return require('x')").is_err());
    }
}
