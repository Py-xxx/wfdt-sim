//! DE's Public Export: an LZMA-compressed index listing `<file>!<hash>`
//! lines, and one JSON manifest per file at a hash-pinned URL.

use anyhow::{bail, Context, Result};
use serde_json::Value;

pub const INDEX_URL: &str = "https://origin.warframe.com/PublicExport/index_en.txt.lzma";
pub const MANIFEST_BASE: &str = "http://content.warframe.com/PublicExport/Manifest/";

pub const WEAPONS: &str = "ExportWeapons_en.json";
pub const UPGRADES: &str = "ExportUpgrades_en.json";
pub const WARFRAMES: &str = "ExportWarframes_en.json";
/// Relics and arcanes; arcanes are the entries with `levelStats`.
pub const ARCANES: &str = "ExportRelicArcane_en.json";
/// Sentinels and beasts (not hounds or MOAs: those are built from parts).
pub const SENTINELS: &str = "ExportSentinels_en.json";

/// Manifests the importer reads.
pub const NEEDED: [&str; 5] = [WEAPONS, UPGRADES, WARFRAMES, ARCANES, SENTINELS];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexEntry {
    pub file: String,
    pub hash: String,
}

impl IndexEntry {
    /// `ExportWeapons_en.json!00_abc`: the locator and URL suffix.
    pub fn locator(&self) -> String {
        format!("{}!{}", self.file, self.hash)
    }
    pub fn url(&self) -> String {
        format!("{MANIFEST_BASE}{}", self.locator())
    }
}

pub fn decompress_index(lzma: &[u8]) -> Result<String> {
    let mut out = Vec::new();
    lzma_rs::lzma_decompress(&mut std::io::Cursor::new(lzma), &mut out).context("decompressing export index")?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

pub fn parse_index(text: &str) -> Result<Vec<IndexEntry>> {
    let entries: Vec<IndexEntry> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .filter_map(|l| {
            let (file, hash) = l.split_once('!')?;
            Some(IndexEntry { file: file.to_string(), hash: hash.to_string() })
        })
        .collect();
    if entries.is_empty() {
        bail!("export index is empty or malformed");
    }
    Ok(entries)
}

/// Parses a manifest. The export has shipped raw control characters inside
/// strings before; if strict parsing fails, those are escaped and parsing
/// is retried.
pub fn parse_manifest(bytes: &[u8]) -> Result<Value> {
    match serde_json::from_slice(bytes) {
        Ok(v) => Ok(v),
        Err(first) => {
            let fixed = escape_control_chars_in_strings(bytes);
            serde_json::from_slice(&fixed).with_context(|| format!("manifest is not JSON (strict parse: {first})"))
        }
    }
}

fn escape_control_chars_in_strings(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 64);
    let (mut in_str, mut escaped) = (false, false);
    for &b in bytes {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            } else if b < 0x20 {
                match b {
                    b'\n' => out.extend_from_slice(b"\\n"),
                    b'\r' => out.extend_from_slice(b"\\r"),
                    b'\t' => out.extend_from_slice(b"\\t"),
                    _ => out.extend_from_slice(format!("\\u{b:04x}").as_bytes()),
                }
                continue;
            }
        } else if b == b'"' {
            in_str = true;
        }
        out.push(b);
    }
    out
}

/// The parsed manifests one import needs.
#[derive(Debug, Clone)]
pub struct ExportBundle {
    pub weapons: Vec<Value>,
    pub upgrades: Vec<Value>,
    pub mod_sets: Vec<Value>,
    pub warframes: Vec<Value>,
    pub arcanes: Vec<Value>,
    pub sentinels: Vec<Value>,
    pub weapons_loc: String,
    pub upgrades_loc: String,
    pub warframes_loc: String,
    pub arcanes_loc: String,
    pub sentinels_loc: String,
}

impl ExportBundle {
    /// `docs` maps manifest file name to (locator, raw bytes).
    pub fn from_documents(docs: &std::collections::BTreeMap<String, (String, Vec<u8>)>) -> Result<Self> {
        let get = |name: &str| -> Result<(String, Value)> {
            let (loc, bytes) = docs.get(name).with_context(|| format!("missing manifest {name}"))?;
            Ok((loc.clone(), parse_manifest(bytes).with_context(|| format!("parsing {name}"))?))
        };
        let list =
            |v: &Value, key: &str| -> Vec<Value> { v.get(key).and_then(Value::as_array).cloned().unwrap_or_default() };
        let (weapons_loc, w) = get(WEAPONS)?;
        let (upgrades_loc, u) = get(UPGRADES)?;
        let (warframes_loc, f) = get(WARFRAMES)?;
        let (arcanes_loc, a) = get(ARCANES)?;
        let (sentinels_loc, sn) = get(SENTINELS)?;
        let bundle = ExportBundle {
            weapons: list(&w, "ExportWeapons"),
            upgrades: list(&u, "ExportUpgrades"),
            mod_sets: list(&u, "ExportModSet"),
            warframes: list(&f, "ExportWarframes"),
            arcanes: list(&a, "ExportRelicArcane"),
            sentinels: list(&sn, "ExportSentinels"),
            weapons_loc,
            upgrades_loc,
            warframes_loc,
            arcanes_loc,
            sentinels_loc,
        };
        if bundle.weapons.is_empty()
            || bundle.upgrades.is_empty()
            || bundle.warframes.is_empty()
            || bundle.arcanes.is_empty()
        {
            bail!("a manifest had no entries; the export format may have changed");
        }
        Ok(bundle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_lines_parse() {
        let e = parse_index("ExportWeapons_en.json!00_Co+Kz\nExportManifest.json!00_eh\n").unwrap();
        assert_eq!(e[0].file, "ExportWeapons_en.json");
        assert_eq!(e[0].url(), "http://content.warframe.com/PublicExport/Manifest/ExportWeapons_en.json!00_Co+Kz");
    }

    #[test]
    fn tolerates_raw_newlines_in_strings() {
        let v = parse_manifest(b"{\"a\":\"line1\nline2\",\"b\":[1]}").unwrap();
        assert_eq!(v["a"], "line1\nline2");
    }
}
