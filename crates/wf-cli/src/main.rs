//! `wfsim`: command line for the Warframe build simulator data layer.

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use wf_core::ItemId;
use wf_import::{sync, HttpFetcher, SyncOptions, SyncOutcome};
use wf_store::Store;

#[derive(Parser)]
#[command(name = "wfsim", about = "Warframe build simulator: data layer")]
struct Cli {
    /// SQLite database path.
    #[arg(long, global = true, env = "WFSIM_DB", default_value = "data/wfsim.db")]
    db: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Import game data. Does nothing unless the Public Export hashes changed.
    Sync {
        /// Re-download and re-import everything.
        #[arg(long)]
        force: bool,
        /// Also pick up new wiki revisions when the export is unchanged.
        #[arg(long)]
        wiki: bool,
    },
    /// Data version, counts and source hashes.
    Status,
    /// Print a weapon, mod or Warframe by name (or uniqueName) as JSON.
    Show {
        name: String,
        /// Also print per-field sources and conflicts.
        #[arg(long)]
        sources: bool,
    },
    /// List logged source disagreements, optionally for one field (e.g. `magazine`).
    Conflicts {
        #[arg(long)]
        field: Option<String>,
        #[arg(long, default_value_t = 30)]
        limit: usize,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut store = Store::open(&cli.db)?;
    match cli.cmd {
        Cmd::Sync { force, wiki } => {
            let outcome = sync(&mut store, &HttpFetcher::new(), SyncOptions { force, refresh_wiki: wiki })?;
            match outcome {
                SyncOutcome::UpToDate { data_version } => {
                    println!(
                        "Up to date: Public Export hashes unchanged (data version {}).",
                        data_version.map(|v| v.to_string()).unwrap_or_else(|| "none".into())
                    );
                }
                SyncOutcome::Imported(r) => {
                    println!("Imported data version {}.", r.data_version.id);
                    println!("  export changed: {}", list(&r.changed_export));
                    println!("  wiki changed:   {}", list(&r.changed_wiki));
                    println!("  downloaded:     {}", r.downloaded.len());
                    let c = &r.counts;
                    println!(
                        "  records: {} weapons ({} attacks), {} mods, {} warframes",
                        c.weapons, c.attacks, c.mods, c.warframes
                    );
                    println!("  provenance rows: {}, conflicts: {}", c.provenance, c.conflicts);
                    println!(
                        "  mod stat lines: {} parsed, {} with unknown stat name",
                        r.mod_lines_parsed, r.mod_lines_unparsed
                    );
                    if !r.conflicts_by_field.is_empty() {
                        println!("  conflicts by field:");
                        for (f, n) in r.conflicts_by_field.iter().take(15) {
                            println!("    {n:>5}  {f}");
                        }
                    }
                    for n in &r.notes {
                        println!("  note: {n}");
                    }
                }
            }
        }
        Cmd::Status => {
            match store.latest_data_version()? {
                None => println!("No data yet. Run `wfsim sync`."),
                Some(dv) => {
                    let c = store.counts()?;
                    println!("Data version {} imported {}", dv.id, dv.created_at);
                    println!(
                        "{} weapons ({} attacks), {} mods, {} warframes, {} conflicts",
                        c.weapons, c.attacks, c.mods, c.warframes, c.conflicts
                    );
                    println!("Public Export:");
                    for (f, h) in store.sync_hashes(wf_core::SourceKind::PublicExport)? {
                        println!("  {f}!{h}");
                    }
                    println!("Wiki:");
                    for (p, r) in store.sync_hashes(wf_core::SourceKind::Wiki)? {
                        println!("  {p}@{r}");
                    }
                }
            }
        }
        Cmd::Show { name, sources } => {
            let mut found: Vec<(ItemId, serde_json::Value)> = Vec::new();
            let id = ItemId::new(name.clone());
            if let Some(w) = store.weapon(&id)? {
                found.push((w.id.clone(), serde_json::to_value(w)?));
            }
            if let Some(m) = store.mod_by_id(&id)? {
                found.push((m.id.clone(), serde_json::to_value(m)?));
            }
            if let Some(f) = store.warframe(&id)? {
                found.push((f.id.clone(), serde_json::to_value(f)?));
            }
            if found.is_empty() {
                for w in store.weapons_named(&name)? {
                    found.push((w.id.clone(), serde_json::to_value(w)?));
                }
                for m in store.mods_named(&name)? {
                    found.push((m.id.clone(), serde_json::to_value(m)?));
                }
                for f in store.warframes_named(&name)? {
                    found.push((f.id.clone(), serde_json::to_value(f)?));
                }
            }
            if found.is_empty() {
                bail!("nothing named {name:?}");
            }
            for (id, v) in found {
                println!("{}", serde_json::to_string_pretty(&strip_sources(v))?);
                if sources {
                    for p in store.provenance(&id)? {
                        println!("  source  {:<32} {:<14} {}", p.field, p.chosen.kind.as_str(), p.chosen.locator);
                    }
                    for c in store.conflicts(&id)? {
                        let vals: Vec<String> =
                            c.values.iter().map(|(s, v)| format!("{}={}", s.kind.as_str(), v)).collect();
                        println!("  CONFLICT {:<31} kept {:<14} {}", c.field, c.resolution.as_str(), vals.join("  "));
                    }
                }
            }
        }
        Cmd::Conflicts { field, limit } => {
            let conn = store.conn();
            let mut stmt = conn.prepare(
                "SELECT c.entity_kind, c.entity_id, COALESCE(w.name, m.name, f.name), c.field, c.resolution, c.values_json
                 FROM conflicts c
                 LEFT JOIN weapons w ON w.id = c.entity_id
                 LEFT JOIN mods m ON m.id = c.entity_id
                 LEFT JOIN warframes f ON f.id = c.entity_id
                 WHERE ?1 IS NULL OR c.field = ?1 OR c.field LIKE '%.' || ?1
                 ORDER BY c.entity_kind, 3, c.field LIMIT ?2",
            )?;
            let rows = stmt.query_map((field.clone(), limit as i64), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })?;
            for row in rows {
                let (kind, name, field, res, vals) = row?;
                println!("{kind:<8} {name:<28} {field:<28} kept {res:<14} {vals}");
            }
        }
    }
    Ok(())
}

fn list(v: &[String]) -> String {
    if v.is_empty() {
        "none".into()
    } else {
        v.join(", ")
    }
}

/// Collapses `{"value": x, "source": s}` to `x` for readable output.
fn strip_sources(v: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match v {
        Value::Object(map) => {
            if map.len() == 2 && map.contains_key("value") && map.contains_key("source") {
                return strip_sources(map["value"].clone());
            }
            Value::Object(map.into_iter().map(|(k, v)| (k, strip_sources(v))).collect())
        }
        Value::Array(a) => Value::Array(a.into_iter().map(strip_sources).collect()),
        other => other,
    }
}
