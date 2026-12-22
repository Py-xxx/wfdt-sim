//! Sync: fetch what changed, merge everything, write one data version.

use crate::export::{self, ExportBundle, IndexEntry};
use crate::fetch::{fnv1a, Fetcher};
use crate::merge::{
    merge_arcanes, merge_companions, merge_enemies, merge_frames, merge_mods, merge_weapons, Ctx, Merged,
};
use crate::wiki::{self, WikiBundle};
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use wf_core::{DataVersion, SourceKind, Stat};
use wf_store::{Counts, ImportBatch, Store};

#[derive(Debug, Clone, Copy, Default)]
pub struct SyncOptions {
    /// Re-import even if no hash changed, and re-download every document.
    pub force: bool,
    /// Also check the wiki for new revisions when the export is unchanged.
    pub refresh_wiki: bool,
}

#[derive(Debug)]
pub enum SyncOutcome {
    UpToDate { data_version: Option<i64> },
    Imported(ImportReport),
}

#[derive(Debug)]
pub struct ImportReport {
    pub data_version: DataVersion,
    /// Export manifests whose hash changed since the last import.
    pub changed_export: Vec<String>,
    /// Wiki pages whose revision changed since the last import.
    pub changed_wiki: Vec<String>,
    /// Documents actually downloaded (others came from the local cache).
    pub downloaded: Vec<String>,
    pub counts: Counts,
    /// Conflicts per field name, most common first.
    pub conflicts_by_field: Vec<(String, usize)>,
    pub mod_lines_parsed: usize,
    pub mod_lines_unparsed: usize,
    pub notes: Vec<String>,
}

/// Merges parsed sources into an import batch. Pure: no I/O.
pub fn merge_all(ex: &ExportBundle, wk: &WikiBundle) -> Merged {
    let mut ctx = Ctx::default();
    let mut records = Vec::new();
    let mut weapons = merge_weapons(&mut ctx, &ex.weapons, &ex.weapons_loc, &wk.weapons, &mut records);
    crate::co::apply(&mut ctx, &mut weapons, &wk.co_rows, &wk.co_locator);
    let mut mods = merge_mods(&mut ctx, &ex.upgrades, &ex.mod_sets, &ex.upgrades_loc, &wk.mods, &mut records);
    mods.extend(merge_arcanes(&mut ctx, &ex.arcanes, &ex.arcanes_loc, &wk.arcanes, &mut records));
    let warframes = merge_frames(&mut ctx, &ex.warframes, &ex.warframes_loc, &wk.frames, &mut records);
    let enemies = merge_enemies(&mut ctx, &wk.enemies, &mut records);
    let companions = merge_companions(&mut ctx, &ex.sentinels, &ex.sentinels_loc, &wk.companions, &mut records);
    Merged { weapons, mods, warframes, enemies, companions, ctx, source_records: records }
}

pub fn sync(store: &mut Store, fetcher: &dyn Fetcher, opts: SyncOptions) -> Result<SyncOutcome> {
    // 1. Export index: small, always fetched.
    let index_text = export::decompress_index(&fetcher.get(export::INDEX_URL).context("fetching export index")?)?;
    let index = export::parse_index(&index_text)?;
    let by_file: BTreeMap<&str, &IndexEntry> = index.iter().map(|e| (e.file.as_str(), e)).collect();
    let last = store.sync_hashes(SourceKind::PublicExport)?;
    let changed_export: Vec<String> = export::NEEDED
        .iter()
        .filter(|f| by_file.get(*f).map(|e| e.hash.as_str()) != last.get(**f).map(String::as_str))
        .map(|f| f.to_string())
        .collect();

    // 2. Wiki revisions: one cheap request, only when needed.
    let check_wiki = opts.force || opts.refresh_wiki || !changed_export.is_empty();
    if !check_wiki {
        return Ok(SyncOutcome::UpToDate { data_version: store.latest_data_version()?.map(|d| d.id) });
    }
    let pages = wiki::all_pages();
    let revisions =
        wiki::parse_revisions(&fetcher.get(&wiki::revisions_url(&pages)).context("fetching wiki revisions")?)?;
    let last_wiki = store.sync_hashes(SourceKind::Wiki)?;
    let changed_wiki: Vec<String> =
        pages.iter().filter(|p| revisions.get(**p) != last_wiki.get(**p)).map(|p| p.to_string()).collect();
    if !opts.force && changed_export.is_empty() && changed_wiki.is_empty() {
        return Ok(SyncOutcome::UpToDate { data_version: store.latest_data_version()?.map(|d| d.id) });
    }

    // 3. Documents: from cache when the hash matches, else download.
    let mut downloaded = Vec::new();
    let mut export_docs = BTreeMap::new();
    for f in export::NEEDED {
        let entry = by_file.get(f).with_context(|| format!("{f} is missing from the export index"))?;
        let cached = store.source_file(SourceKind::PublicExport, f)?;
        let bytes = match cached {
            Some((h, c)) if h == entry.hash && !opts.force => c,
            _ => {
                let c = fetcher.get(&entry.url()).with_context(|| format!("downloading {f}"))?;
                store.put_source_file(SourceKind::PublicExport, f, &entry.hash, &c)?;
                downloaded.push(entry.locator());
                c
            }
        };
        export_docs.insert(f.to_string(), (entry.locator(), bytes));
    }
    let mut wiki_docs = BTreeMap::new();
    for page in &pages {
        let rev = revisions.get(*page).with_context(|| format!("no revision for {page}"))?;
        let cached = store.source_file(SourceKind::Wiki, page)?;
        let (rev, text) = match cached {
            Some((h, c)) if &h == rev && !opts.force => {
                (h, String::from_utf8(c).context("cached wiki page is not UTF-8")?)
            }
            _ => {
                let (rid, text) = wiki::parse_content(&fetcher.get(&wiki::content_url(page))?)
                    .with_context(|| format!("downloading {page}"))?;
                store.put_source_file(SourceKind::Wiki, page, &rid, text.as_bytes())?;
                downloaded.push(format!("{page}@{rid}"));
                (rid, text)
            }
        };
        wiki_docs.insert(page.to_string(), (rev, text));
    }

    // 4. Parse, merge, write.
    let ex = ExportBundle::from_documents(&export_docs)?;
    let wk = WikiBundle::from_documents(&wiki_docs)?;
    let merged = merge_all(&ex, &wk);

    let manifest_hashes: BTreeMap<String, String> = index.iter().map(|e| (e.file.clone(), e.hash.clone())).collect();
    let wiki_revisions: BTreeMap<String, String> = wiki_docs.iter().map(|(p, (r, _))| (p.clone(), r.clone())).collect();
    let mut sync_state = Vec::new();
    for f in export::NEEDED {
        sync_state.push((SourceKind::PublicExport, f.to_string(), by_file[f].hash.clone()));
    }
    for (p, r) in &wiki_revisions {
        sync_state.push((SourceKind::Wiki, p.clone(), r.clone()));
    }
    let report_base = summarize(&merged);
    let batch = ImportBatch {
        index_hash: fnv1a(index_text.as_bytes()),
        manifest_hashes,
        wiki_revisions,
        weapons: merged.weapons,
        mods: merged.mods,
        warframes: merged.warframes,
        enemies: merged.enemies,
        companions: merged.companions,
        provenance: merged.ctx.provenance,
        conflicts: merged.ctx.conflicts,
        source_records: merged.source_records,
        sync_state,
    };
    let dv = store.write_import(&batch)?;
    Ok(SyncOutcome::Imported(ImportReport {
        data_version: dv,
        changed_export,
        changed_wiki,
        downloaded,
        counts: store.counts()?,
        conflicts_by_field: report_base.0,
        mod_lines_parsed: report_base.1,
        mod_lines_unparsed: report_base.2,
        notes: merged.ctx.notes,
    }))
}

/// (conflicts per field, parsed mod stat lines, unparsed mod stat lines)
fn summarize(m: &Merged) -> (Vec<(String, usize)>, usize, usize) {
    let mut by_field: BTreeMap<String, usize> = BTreeMap::new();
    for c in &m.ctx.conflicts {
        // Group attacks[3].fire_rate under attacks[].fire_rate.
        let f = regex_lite_brackets(&c.field);
        *by_field.entry(format!("{}.{}", c.kind.as_str(), f)).or_default() += 1;
    }
    let mut v: Vec<_> = by_field.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let (mut ok, mut bad) = (0, 0);
    for md in &m.mods {
        for r in &md.ranks {
            for s in &r.stats {
                if matches!(s.stat, Stat::Unparsed(_)) {
                    bad += 1
                } else {
                    ok += 1
                }
            }
        }
    }
    (v, ok, bad)
}

fn regex_lite_brackets(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut skip = false;
    for c in s.chars() {
        match c {
            '[' => {
                skip = true;
                out.push('[');
            }
            ']' => {
                skip = false;
                out.push(']');
            }
            _ if skip => {}
            _ => out.push(c),
        }
    }
    out
}
