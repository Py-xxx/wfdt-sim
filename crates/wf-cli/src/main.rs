//! `thicc`: command line for the Warframe build simulator.

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use wf_calib::catalog::StoreCatalog;
use wf_core::ItemId;
use wf_engine::{calculate_build, Build, HitReport, Target};
use wf_import::{sync, HttpFetcher, SyncOptions, SyncOutcome};
use wf_sim::{Preset, RealismInput, Scenario, SimOptions, SimReport, Spread};
use wf_store::Store;

#[derive(Parser)]
#[command(name = "thicc", about = "Dummy Thicc: Warframe build simulator. How thicc is it, really?")]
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
    /// Print a weapon, mod, Warframe or enemy by name (or uniqueName) as JSON.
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
    /// Calculate one hit of a build against a target.
    Calc {
        /// Build as JSON, or a path to a JSON file.
        build: String,
        /// Target as JSON, or a path to a JSON file (default: no faction, no armor).
        #[arg(long)]
        target: Option<String>,
        /// Print the full result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Simulate a build in a scenario many times (median, 10-90% range).
    Sim {
        /// Build as JSON, or a path to a JSON file.
        build: String,
        /// Scenario as JSON or a path, e.g. `{"kind":"room","level":100,"enemies":[{"unit":"Lancer","count":6}]}`.
        #[arg(long)]
        scenario: String,
        /// Player realism: a preset name (casual, good, perfect) or JSON with overrides.
        #[arg(long, default_value = "good")]
        player: String,
        #[arg(long, default_value_t = 200)]
        runs: u32,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Seconds of the first run to print event by event.
        #[arg(long, default_value_t = 0.0)]
        trace: f64,
        /// Print the full result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Synergies in a build: each part's worth and each linked pair's value, from matched fights.
    Audit {
        /// Build as JSON, or a path to a JSON file.
        build: String,
        #[arg(long)]
        scenario: String,
        /// Player realism: a preset name (casual, good, perfect) or JSON with overrides.
        #[arg(long, default_value = "good")]
        player: String,
        #[arg(long, default_value_t = 100)]
        runs: u32,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        /// Measure only this pair: two parts like "cast: Roar" "arcane: Cascadia Flare".
        #[arg(long, num_args = 2)]
        pair: Vec<String>,
        /// Also measure pairs the tags don't link.
        #[arg(long)]
        all_pairs: bool,
        /// List the parts, their tags and links without simulating.
        #[arg(long)]
        tags_only: bool,
        #[arg(long)]
        json: bool,
    },
    /// Search for the best builds: screen with the calculator, rank by simulation.
    Optimize {
        /// Request as JSON or a path: {"build": {...}, "scenario": {...}, ...}.
        request: String,
        /// Print the full result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Search a whole loadout: optimize the weapon, then try its best builds with each Warframe setup and companion.
    Loadout {
        /// Request as JSON or a path: an optimize request plus "frames", "companions", "beam",
        /// "companion_search", "frame_search" and "levels".
        request: String,
        /// Print the full result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// List the mechanics rules the calculator uses, with status and source.
    Rules {
        /// Only the assumed ones.
        #[arg(long)]
        assumed: bool,
        /// Only rules with this status (measured, wiki_stated, assumed, contradicted, needs_recheck, testable).
        #[arg(long)]
        status: Option<String>,
    },
    /// How much a result depends on unconfirmed rules (each alternative, same seed).
    Sensitivity {
        build: String,
        /// Measure a simulated scenario; without it, one hit against --target.
        #[arg(long)]
        scenario: Option<String>,
        #[arg(long)]
        target: Option<String>,
        #[arg(long, default_value_t = 60)]
        runs: u32,
    },
    /// Plan a Simulacrum test for a rule (built-in setup if no build) or a build, and save it.
    PlanTest {
        #[arg(long)]
        rule: Option<String>,
        #[arg(long)]
        build: Option<String>,
        /// {"enemy": "Heavy Gunner", "level": 100, "statuses": {...}} or a raw Target.
        #[arg(long)]
        target: Option<String>,
        #[arg(long)]
        scenario: Option<String>,
        /// What to read, comma-separated keys or prefixes (e.g. fight.survival.hits_taken,fight.enemies_per_swing).
        /// Needed for a rule with no alternative.
        #[arg(long, value_delimiter = ',')]
        observe: Vec<String>,
        /// Realism for the simulated fight (preset or JSON); perfect play when left out.
        #[arg(long)]
        player: Option<String>,
    },
    /// Store, list or forget a realism value measured in the Simulacrum (e.g. melee_arc 140).
    Measure {
        /// The realism field; leave out to list stored values.
        field: Option<String>,
        /// The measured value (JSON: a number or true/false).
        value: Option<String>,
        /// What was measured and how: game patch, setup, number of tries.
        #[arg(long)]
        note: Option<String>,
        /// The test id the value came from.
        #[arg(long)]
        test: Option<i64>,
        /// Forget the field's measured value.
        #[arg(long)]
        remove: bool,
    },
    /// Plan a Simulacrum test of the damage a Warframe build takes from an enemy.
    IncomingTest {
        /// Build as JSON (with "frame"), or a path to a JSON file
        build: String,
        #[arg(long)]
        enemy: String,
        #[arg(long, default_value_t = 100.0)]
        level: f64,
        /// Enemies for the time-to-down run.
        #[arg(long, default_value_t = 3)]
        count: u32,
    },
    /// Record observations for a planned test: [{"key": "dot.Slash.ticks", "value": 7}, ...].
    RecordTest { test: i64, observations: String },
    /// Planned and recorded tests.
    Tests {
        #[arg(long)]
        subject: Option<String>,
    },
    /// Stored runs whose rules or data changed since they ran.
    Stale,
    /// Read new patch notes on the wiki and flag the rules they mention.
    Patches {
        #[arg(long, default_value_t = 2)]
        pages: usize,
    },
    /// Clear tests' and patch notes' effect on a rule.
    ResetRule { id: String },
    /// Ability numbers: one ability by name, or a Warframe's four.
    Ability { name: String },
    /// Ability scripts: stored ones and those in use; with --api, the script API.
    Scripts {
        #[arg(long)]
        ability: Option<String>,
        #[arg(long)]
        api: bool,
        /// Validate every built-in script against its ability's stored data.
        #[arg(long)]
        check: bool,
    },
    /// Save a Rhai script for an ability as a draft and validate it.
    ScriptDraft {
        ability: String,
        /// Path to the .rhai file
        file: String,
        #[arg(long)]
        note: Option<String>,
    },
    /// Make a validated script the one in use for its ability.
    ScriptPromote { id: i64 },
    /// A build's Warframe: stats with their sources, and what each cast does.
    Frame {
        /// Build as JSON (with "frame"), or a path to a JSON file
        build: String,
    },
    /// Quick survivability check of a Warframe build (no fight): EHP with
    /// and without its defensive casts, shield gate, and hits to go down.
    Survival {
        /// Build as JSON (with "frame"), or a path to a JSON file
        build: String,
        /// An enemy to check against.
        #[arg(long)]
        enemy: Option<String>,
        /// Enemy level (Steel Path's +100 included).
        #[arg(long, default_value_t = 100.0)]
        level: f64,
    },
}

/// Saves a plan and prints it.
fn print_plan(store: &Store, p: &wf_calib::Plan) -> anyhow::Result<()> {
    let id = wf_calib::save_plan(store, p)?;
    println!("test {id}: {} {}", p.kind, p.subject);
    for (i, s) in p.steps.iter().enumerate() {
        println!("  {}. {s}", i + 1);
    }
    println!("read:");
    for o in &p.observe {
        let vals: Vec<String> = p
            .hypotheses
            .iter()
            .map(|h| format!("{} = {}", h.name, h.values.get(&o.key).cloned().unwrap_or_default()))
            .collect();
        println!("  {:<26} {}  [{}]", o.key, o.what, vals.join("; "));
    }
    for (k, n) in &p.samples_needed {
        println!("  {k}: count about {n} procs to tell the readings apart");
    }
    for n in &p.notes {
        println!("note: {n}");
    }
    Ok(())
}

fn print_opt(r: &wf_opt::OptimizeResult) {
    let s = &r.search;
    println!("{} — {}  objective {:?}", r.weapon, r.attack, r.objective);
    println!(
        "pool {} mods ({} pruned), {} element plans, {} screened, {} simulated × {} runs, {:.1} s",
        s.pool.len(),
        s.pruned.len(),
        s.element_plans,
        s.screened,
        s.simulated,
        s.runs_each,
        s.seconds
    );
    println!("best per element combination:");
    for e in r.by_elements.iter().take(12) {
        println!("  {:>10.3}  {:<28} [{}]  {}", e.value, e.elements, e.arcanes.join(", "), e.mods.join(", "));
    }
    for b in &r.builds {
        let mods: Vec<String> = b
            .build
            .mods
            .iter()
            .map(|m| match m {
                wf_engine::BuildMod::Named { name, .. } => name.clone(),
                wf_engine::BuildMod::Custom { custom } => custom.name.clone(),
            })
            .collect();
        let arcanes: Vec<String> = b
            .build
            .arcanes
            .iter()
            .map(|m| match m {
                wf_engine::BuildMod::Named { name, .. } => name.clone(),
                wf_engine::BuildMod::Custom { custom } => custom.name.clone(),
            })
            .collect();
        println!(
            "#{} {:.3} ({:.3} - {:.3})  {}  [{}]{}",
            b.rank,
            b.value,
            b.range.0,
            b.range.1,
            b.elements.join("+"),
            arcanes.join(", "),
            b.fit.as_ref().map(|f| format!("  drain {}/{} forma {}", f.drain, f.capacity, f.forma)).unwrap_or_default()
        );
        println!("   {}{}", mods.join(", "), b.exilus.as_ref().map(|e| format!("  + exilus {e}")).unwrap_or_default());
        if let Some(a) = &b.analysis {
            for w in &a.worth {
                println!(
                    "     {:<26} kept without {:>5.2}{}",
                    w.name,
                    w.kept_without,
                    w.best_replacement
                        .as_ref()
                        .map(|r| format!("   best swap {} ({:.2})", r.name, r.relative))
                        .unwrap_or_default()
                );
            }
            for c in &a.scenarios {
                println!("     in {}: {:.3} ({:.3} - {:.3})", c.scenario, c.value, c.range.0, c.range.1);
            }
        }
    }
    if !r.notes.is_empty() {
        println!("notes:");
        for n in &r.notes {
            println!("  {n}");
        }
    }
    println!("assumed: {}", r.assumed.join(", "));
}

/// Inline JSON, or the contents of a file.
fn json_arg<T: serde::de::DeserializeOwned>(arg: &str) -> Result<T> {
    let text = if arg.trim_start().starts_with('{') { arg.to_string() } else { std::fs::read_to_string(arg)? };
    Ok(serde_json::from_str(&text)?)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut store = Store::open(&cli.db)?;
    wf_calib::load_overrides(&store)?;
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
                    match wf_calib::patches::watch(&store, &HttpFetcher::new(), 2) {
                        Ok(w) => println!(
                            "  patch notes: {} new section(s){}, {} rule(s) flagged for re-check",
                            w.new_sections.len(),
                            if w.baseline { " (baseline)" } else { "" },
                            w.flagged.len()
                        ),
                        Err(e) => println!("  patch notes: not read ({e})"),
                    }
                    println!("  export changed: {}", list(&r.changed_export));
                    println!("  wiki changed:   {}", list(&r.changed_wiki));
                    println!("  downloaded:     {}", r.downloaded.len());
                    let c = &r.counts;
                    println!(
                        "  records: {} weapons ({} attacks), {} mods, {} warframes, {} enemies",
                        c.weapons, c.attacks, c.mods, c.warframes, c.enemies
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
            let a = wf_import::abilities::sync(&store, &HttpFetcher::new(), force)?;
            println!(
                "Abilities: {} checked, {} updated, {} without an article or infobox, {} with unread fields.",
                a.checked,
                a.updated.len(),
                a.missing.len(),
                a.unparsed.len()
            );
            if !a.missing.is_empty() {
                println!("  missing: {}", a.missing.join(", "));
            }
        }
        Cmd::Status => match store.latest_data_version()? {
            None => println!("No data yet. Run `thicc sync`."),
            Some(dv) => {
                let c = store.counts()?;
                println!("Data version {} imported {}", dv.id, dv.created_at);
                println!(
                    "{} weapons ({} attacks), {} mods, {} warframes, {} enemies, {} conflicts",
                    c.weapons, c.attacks, c.mods, c.warframes, c.enemies, c.conflicts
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
        },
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
            if let Some(e) = store.enemy(&id)? {
                found.push((e.id.clone(), serde_json::to_value(e)?));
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
                for e in store.enemies_named(&name)? {
                    found.push((e.id.clone(), serde_json::to_value(e)?));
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
        Cmd::Calc { build, target, json } => {
            let build: Build = json_arg(&build)?;
            let target: Target = match target {
                Some(t) => json_arg(&t)?,
                None => Target::default(),
            };
            let report = calculate_build(&StoreCatalog::new(&store), &build, &target).map_err(anyhow::Error::msg)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print_report(&report);
            }
        }
        Cmd::Audit { build, scenario, player, runs, seed, pair, all_pairs, tags_only, json } => {
            let build: Build = json_arg(&build)?;
            let scenario: Scenario = json_arg(&scenario)?;
            let realism = realism_of(&store, &player)?;
            let cat = StoreCatalog::new(&store);
            if tags_only {
                let r = wf_engine::resolve(&cat, &build).map_err(anyhow::Error::msg)?;
                let parts = wf_synergy::tags::of_loadout(&cat, &r, &build);
                for t in &parts {
                    let j = |v: &[wf_synergy::Tag]| v.iter().map(|t| t.as_str()).collect::<Vec<_>>().join(", ");
                    println!("{:<34} produces [{}] uses [{}]", t.part.label(), j(&t.produces), j(&t.uses));
                }
                for l in wf_synergy::graph::links(&parts) {
                    if !l.generic {
                        println!("  {}", l.describe());
                    }
                }
                return Ok(());
            }
            let pairs = match pair.as_slice() {
                [a, b] => vec![(
                    wf_synergy::Part::parse(a).map_err(anyhow::Error::msg)?,
                    wf_synergy::Part::parse(b).map_err(anyhow::Error::msg)?,
                )],
                _ => vec![],
            };
            let req = wf_synergy::measure::Request {
                build: &build,
                scenario: &scenario,
                objective: None,
                realism: &realism,
                runs,
                seed,
            };
            let r =
                wf_synergy::measure::audit(&cat, &cat, &req, &pairs, all_pairs, &|_| {}).map_err(anyhow::Error::msg)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                println!("{:?}: {:.2} ({} runs per variant)", r.objective, r.value, r.runs);
                println!("worth of each part (loadout with it vs without):");
                for w in &r.worth {
                    println!("  {:<34} {:+7.1}%  ±{:.1}", w.part.label(), w.value_pct, w.noise_pct);
                }
                println!("pairs:");
                for p in &r.pairs {
                    println!(
                        "  {} + {}: {:+.1}% ±{:.1}{}",
                        p.a,
                        p.b,
                        p.synergy_pct,
                        p.noise_pct,
                        if p.distinguishable { "" } else { "  (within noise)" }
                    );
                    for l in &p.links {
                        println!("      {l}");
                    }
                }
                for f in &r.flags {
                    println!("flag: {f}");
                }
                if !r.assumed.is_empty() {
                    println!("assumed rules: {}", r.assumed.join(", "));
                }
            }
        }
        Cmd::Sim { build, scenario, player, runs, seed, trace, json } => {
            let build: Build = json_arg(&build)?;
            let scenario: Scenario = json_arg(&scenario)?;
            let realism = realism_of(&store, &player)?;
            let opts = SimOptions { runs, seed, trace_seconds: trace, realism };
            let cat = StoreCatalog::new(&store);
            let report = wf_sim::simulate(&cat, &cat, &build, &scenario, &opts).map_err(anyhow::Error::msg)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print_sim(&report);
            }
        }
        Cmd::Optimize { request, json } => {
            let req: wf_opt::OptimizeRequest = json_arg(&request)?;
            let cat = StoreCatalog::new(&store);
            let cancel = std::sync::atomic::AtomicBool::new(false);
            let progress = |p: wf_opt::Progress| eprintln!("[{:>3.0}%] {}", p.fraction * 100.0, p.stage);
            let r = wf_opt::optimize(&cat, &req, &progress, &cancel).map_err(anyhow::Error::msg)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                print_opt(&r);
            }
        }
        Cmd::Loadout { request, json } => {
            let req: wf_opt::LoadoutRequest = json_arg(&request)?;
            let cat = StoreCatalog::new(&store);
            let cancel = std::sync::atomic::AtomicBool::new(false);
            let progress = |p: wf_opt::Progress| eprintln!("[{:>3.0}%] {}", p.fraction * 100.0, p.stage);
            let r = wf_opt::optimize_loadout(&cat, &req, &progress, &cancel).map_err(anyhow::Error::msg)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                for c in &r.combinations {
                    let pet = c.build.companion.as_ref().map(|p| p.name.as_str()).unwrap_or("no companion");
                    let frame = c.build.frame.as_ref().map(|f| f.warframe.as_str()).unwrap_or("no Warframe");
                    let mods: Vec<String> = c
                        .build
                        .mods
                        .iter()
                        .map(|m| match m {
                            wf_engine::BuildMod::Named { name, .. } => name.clone(),
                            wf_engine::BuildMod::Custom { custom } => custom.name.clone(),
                        })
                        .collect();
                    println!(
                        "#{} {:.2} ({:.2}–{:.2})  {} + {} + {}{}",
                        c.rank,
                        c.value,
                        c.range.0,
                        c.range.1,
                        frame,
                        pet,
                        mods.join(", "),
                        c.companion_gain_pct.map(|g| format!("  companion {g:+.0}%")).unwrap_or_default()
                    );
                    for l in &c.levels {
                        println!(
                            "     level {:>5}: {:.2} ({:.2}–{:.2}){}",
                            l.level,
                            l.value,
                            l.range.0,
                            l.range.1,
                            l.survival_chance.map(|s| format!("  survival {:.0}%", s * 100.0)).unwrap_or_default()
                        );
                    }
                }
                if let Some(f) = &r.frame_search {
                    let fb = &f.frame;
                    let names = |v: &[wf_engine::BuildMod]| -> String {
                        v.iter()
                            .map(|m| match m {
                                wf_engine::BuildMod::Named { name, .. } => name.clone(),
                                wf_engine::BuildMod::Custom { custom } => custom.name.clone(),
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    println!("warframe search ({} simulations, {}):", f.simulations, f.stopped);
                    if let Some(h) = &fb.helminth {
                        println!("  helminth: {} for {}", h.ability, h.replaces);
                    }
                    println!("  mods: {}", names(&fb.mods));
                    if !fb.arcanes.is_empty() {
                        println!("  arcanes: {}", names(&fb.arcanes));
                    }
                    if !fb.shards.is_empty() {
                        println!("  shards: {}", fb.shards.join(", "));
                    }
                    if let Some(fit) = &f.fit {
                        println!(
                            "  capacity: {} of {} (aura +{}), {} Forma",
                            fit.fit.drain, fit.fit.capacity, fit.aura_capacity, fit.fit.forma
                        );
                    }
                    println!("  added in order: {}", f.added.join("; "));
                    for h in f.helminth_ranking.iter().take(6) {
                        println!(
                            "  {}: {:.2}{}{}",
                            h.choice,
                            h.value,
                            h.survival_chance.map(|s| format!("  survival {:.0}%", s * 100.0)).unwrap_or_default(),
                            if h.final_mods { "" } else { "  (given mods)" }
                        );
                    }
                }
                for n in &r.notes {
                    println!("note: {n}");
                }
            }
        }
        Cmd::Rules { assumed, status } => {
            use wf_engine::rules;
            let want = status.map(|s| s.to_ascii_lowercase().replace('_', ""));
            for r in rules::RULES.iter().filter_map(|r| rules::effective(r.id)) {
                let o = rules::override_of(r.id).unwrap_or_default();
                if assumed && r.status != rules::RuleStatus::Assumed {
                    continue;
                }
                if let Some(w) = &want {
                    let ok = format!("{:?}", r.status).to_ascii_lowercase() == *w
                        || w == "needsrecheck" && o.needs_recheck.is_some()
                        || w == "testable" && rules::alternatives_of(r.id).next().is_some();
                    if !ok {
                        continue;
                    }
                }
                println!("{:<34} {:<12} {}", r.id, format!("{:?}", r.status), r.statement);
                let alts: Vec<&str> = rules::alternatives_of(r.id).map(|a| a.name).collect();
                if !alts.is_empty() {
                    println!("{:<47} alternatives: {}", "", alts.join(", "));
                }
                if let Some(a) = &o.adopted {
                    println!("{:<47} adopted by test: {a}", "");
                }
                if let Some(w) = &o.needs_recheck {
                    println!("{:<47} NEEDS RE-CHECK: {w}", "");
                }
                if !r.note.is_empty() {
                    println!("{:<47} note: {}", "", r.note);
                }
                if !r.source.is_empty() {
                    println!("{:<47} {}", "", r.source);
                }
            }
        }
        Cmd::Sensitivity { build, scenario, target, runs } => {
            let build: Build = json_arg(&build)?;
            let cat = StoreCatalog::new(&store);
            let s = match scenario {
                Some(sc) => {
                    let sc: Scenario = json_arg(&sc)?;
                    let opts = SimOptions { runs, seed: 1, trace_seconds: 0.0, realism: wf_sim::Realism::default() };
                    wf_calib::sensitivity::simulated(&cat, &cat, &build, &sc, &opts, None, false)
                }
                None => {
                    let t: serde_json::Value = match target {
                        Some(t) => json_arg(&t)?,
                        None => serde_json::json!({}),
                    };
                    let (t, _) =
                        wf_calib::target_from_json(&cat, &t, &mut Default::default()).map_err(anyhow::Error::msg)?;
                    wf_calib::sensitivity::hit(&cat, &build, &t)
                }
            }
            .map_err(anyhow::Error::msg)?;
            println!("{}: {:.4} ({:.4} - {:.4})", s.objective, s.current.median, s.current.p10, s.current.p90);
            println!("{}", s.summary);
            for r in &s.rows {
                println!(
                    "  {:<34} {:<13} {:<12} {:>+7.2}%  ({:.4})",
                    r.rule,
                    r.alternative,
                    format!("{:?}", r.status),
                    r.change * 100.0,
                    r.value.median
                );
            }
            if !s.untested.is_empty() {
                println!("uncertain rules with no alternative to run: {}", s.untested.join(", "));
            }
        }
        Cmd::PlanTest { rule, build, target, scenario, observe, player } => {
            let tmpl = rule.as_deref().and_then(wf_calib::plan::template);
            let (bv, tv, extra): (serde_json::Value, serde_json::Value, Vec<String>) = match (&build, &tmpl) {
                (Some(b), _) => (
                    json_arg(b)?,
                    target.as_deref().map(json_arg).transpose()?.unwrap_or(serde_json::json!({})),
                    vec![],
                ),
                (None, Some(t)) => (
                    t.build.clone(),
                    target.as_deref().map(json_arg).transpose()?.unwrap_or_else(|| t.target.clone()),
                    t.steps.iter().map(|s| s.to_string()).collect(),
                ),
                (None, None) => anyhow::bail!("give --build (no built-in setup for this rule)"),
            };
            let b: Build = serde_json::from_value(bv)?;
            let cat = StoreCatalog::new(&store);
            let (t, _) = if tv.as_object().is_some_and(|m| m.is_empty()) {
                (Target::default(), vec![])
            } else {
                wf_calib::target_from_json(&cat, &tv, &mut Default::default()).map_err(anyhow::Error::msg)?
            };
            let sc: Option<Scenario> = scenario.as_deref().map(json_arg).transpose()?;
            let p = wf_calib::plan::plan(
                &cat,
                &cat,
                wf_calib::PlanInput {
                    rule: rule.as_deref(),
                    build: b,
                    target: t,
                    target_json: tv,
                    scenario: sc,
                    extra_steps: extra,
                    observe: observe.clone(),
                    realism: player.as_deref().map(|p| realism_of(&store, p)).transpose()?,
                },
            )
            .map_err(anyhow::Error::msg)?;
            print_plan(&store, &p)?;
        }
        Cmd::Measure { field, value, note, test, remove } => {
            match (field, value) {
                (Some(f), _) if remove => {
                    let had = wf_calib::measured::remove(&store, &f)?;
                    println!("{}", if had { format!("{f}: measured value removed") } else { format!("{f} had none") });
                }
                (Some(f), Some(v)) => {
                    let v: serde_json::Value = serde_json::from_str(&v)?;
                    wf_calib::measured::record(&store, &f, v, note.as_deref().unwrap_or(""), test)?;
                }
                (Some(f), None) => anyhow::bail!("give a value for {f} (or --remove)"),
                (None, _) => {}
            }
            let all = wf_calib::measured::all(&store)?;
            if all.is_empty() {
                println!("no measured realism values");
            }
            for (k, m) in all {
                println!(
                    "  {k:<20} {}  {}{}",
                    m.value,
                    m.note,
                    m.test.map(|t| format!(" (test {t})")).unwrap_or_default()
                );
            }
        }
        Cmd::IncomingTest { build, enemy, level, count } => {
            let b: Build = json_arg(&build)?;
            let p = wf_calib::incoming::plan(
                &StoreCatalog::new(&store),
                wf_calib::incoming::IncomingInput { build: b, enemy: &enemy, level, count },
            )
            .map_err(anyhow::Error::msg)?;
            print_plan(&store, &p)?;
        }
        Cmd::RecordTest { test, observations } => {
            let obs: Vec<wf_calib::Observation> = if observations.trim_start().starts_with('[') {
                serde_json::from_str(&observations)?
            } else {
                serde_json::from_str(&std::fs::read_to_string(&observations)?)?
            };
            let r = wf_calib::record(&store, test, obs)?;
            println!(
                "test {}: {:?}{}",
                r.test,
                r.verdict.outcome,
                r.verdict.hypothesis.map(|h| format!(" ({h})")).unwrap_or_default()
            );
            for c in &r.verdict.checks {
                println!(
                    "  {:<14} {}  matched {:?}",
                    c.hypothesis,
                    if c.consistent { "fits" } else { "does not fit" },
                    c.matched
                );
                for m in &c.mismatched {
                    println!("      {}: saw {} predicted {} ({})", m.key, m.observed, m.predicted, m.allowed);
                }
            }
            println!("change: {}", r.change);
        }
        Cmd::Tests { subject } => {
            for t in store.tests(subject.as_deref(), 100)? {
                let outcome = t.verdict.as_ref().map(|v| v["outcome"].to_string()).unwrap_or_default();
                println!("{:>4}  {:<6} {:<34} {:<9} {} {}", t.id, t.kind, t.subject, t.status, outcome, t.created_at);
            }
        }
        Cmd::Stale => {
            for s in wf_calib::stale(&store, 200)? {
                println!("run {} ({}, {}):", s.run, s.kind, s.created_at);
                for r in s.reasons {
                    println!("  - {r}");
                }
            }
        }
        Cmd::Patches { pages } => {
            let w = wf_calib::patches::watch(&store, &HttpFetcher::new(), pages)?;
            println!(
                "read {} ({} new section(s){})",
                w.pages.join(", "),
                w.new_sections.len(),
                if w.baseline { ", baseline" } else { "" }
            );
            for (sec, f) in &w.flagged {
                println!("  {} -> {} ({}): {}", sec, f.rule, f.term, f.line);
            }
        }
        Cmd::Scripts { ability, api, check } => {
            if api {
                println!("{}", wf_script::API);
                return Ok(());
            }
            if check {
                let all = store.abilities()?;
                let mut bad = 0;
                for (key, src) in wf_script::builtins() {
                    if ability.as_deref().is_some_and(|a| wf_script::key(a) != key) {
                        continue;
                    }
                    let Some(a) = all.iter().find(|a| wf_script::key(&a.name) == key) else {
                        println!("{key:<20} no ability in the store");
                        continue;
                    };
                    let v = wf_script::validate(src, a);
                    if !v.ok {
                        bad += 1;
                    }
                    println!("{key:<20} {}", if v.ok { "ok" } else { "FAILED" });
                    for e in &v.errors {
                        println!("    error: {e}");
                    }
                    if ability.is_some() {
                        for (label, o) in &v.samples {
                            println!("    {label}: {}", serde_json::to_string(o)?);
                        }
                    }
                }
                if bad > 0 {
                    anyhow::bail!("{bad} built-in scripts failed");
                }
                return Ok(());
            }
            for sc in store.scripts(ability.as_deref())? {
                println!(
                    "{:>4}  {:<22} v{:<3} {:<10} {}",
                    sc.id,
                    sc.ability,
                    sc.version,
                    sc.status,
                    sc.note.unwrap_or_default()
                );
            }
            let cat = StoreCatalog::new(&store);
            let used: Vec<String> = cat.scripts().list().into_iter().map(|(k, o)| format!("{k} ({o:?})")).collect();
            println!("in use: {}", used.join(", "));
        }
        Cmd::ScriptDraft { ability, file, note } => {
            let a = store.ability(&ability)?.ok_or_else(|| anyhow::anyhow!("no ability named {ability:?}"))?;
            let src = std::fs::read_to_string(&file)?;
            let rec = store.add_script(&a.name, &src, note.as_deref())?;
            let v = wf_script::validate(&src, &a);
            let status = if v.ok { "validated" } else { "draft" };
            store.set_script_validation(rec.id, status, &serde_json::to_value(&v)?)?;
            println!("script {} ({} v{}): {status}", rec.id, a.name, rec.version);
            for e in &v.errors {
                println!("  error: {e}");
            }
            for (label, o) in &v.samples {
                if let Some(o) = o {
                    let buffs: Vec<String> = o
                        .effects
                        .iter()
                        .map(|e| format!("{:?} {:.4} for {:.1} s", e.buff.kind, e.buff.value, e.duration))
                        .collect();
                    println!(
                        "  {label}: cost {:.1}{} {}",
                        o.cost,
                        o.drain.map(|d| format!(", drain {d:.2}/s")).unwrap_or_default(),
                        buffs.join("; ")
                    );
                }
            }
        }
        Cmd::ScriptPromote { id } => {
            let sc = store.script(id)?.ok_or_else(|| anyhow::anyhow!("no script {id}"))?;
            if sc.status != "validated" {
                bail!("script {id} is {}; only a validated script can be promoted", sc.status);
            }
            let sc = store.promote_script(id)?;
            println!("script {} is now in use for {}", sc.id, sc.ability);
        }
        Cmd::Frame { build } => {
            let b: Build = json_arg(&build)?;
            let fb = b.frame.as_ref().ok_or_else(|| anyhow::anyhow!("the build has no \"frame\""))?;
            let mut rules = wf_engine::rules::RulesUsed::default();
            let rf = wf_engine::frame::resolve_frame(&StoreCatalog::new(&store), fb, &mut rules)
                .map_err(anyhow::Error::msg)?;
            let st = &rf.stats;
            println!(
                "{}: strength {:.0}%, duration {:.0}%, range {:.0}%, efficiency {:.0}%, casting speed +{:.0}%",
                rf.warframe.name,
                st.strength * 100.0,
                st.duration * 100.0,
                st.range * 100.0,
                st.efficiency * 100.0,
                st.casting_speed * 100.0
            );
            println!(
                "  energy {:.0}, health {:.0}, shield {:.0}, armor {:.0}",
                st.energy_max, st.health, st.shield, st.armor
            );
            for (src, stat, v) in &st.sources {
                println!("    {src:<22} {stat:<20} {:+.1}%", v * 100.0);
            }
            println!(
                "  abilities: {}",
                rf.abilities
                    .iter()
                    .map(|a| if a.helminth { format!("{} (Helminth)", a.ability.name) } else { a.ability.name.clone() })
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            for o in &rf.outcomes {
                print!("  cast {}: cost {:.1}, cast time {:.2} s", o.ability, o.cost, o.cast_time);
                if let Some(d) = o.drain {
                    print!(", drain {d:.2}/s");
                }
                println!("{}", if o.refreshable { ", refreshable" } else { "" });
                for e in &o.effects {
                    println!("    {} {:?} {:.4} for {:.1} s", e.buff.label, e.buff.kind, e.buff.value, e.duration);
                }
                for e in &o.enemy {
                    println!("    enemies: {}", serde_json::to_string(e)?);
                }
                for d in &o.defense {
                    println!("    defense: {}", serde_json::to_string(d)?);
                }
            }
            for n in &rf.notes {
                println!("  note: {n}");
            }
            println!("  rules: {}", rules.ids().collect::<Vec<_>>().join(", "));
        }
        Cmd::Survival { build, enemy, level } => {
            let b: Build = json_arg(&build)?;
            let (v, _) = wf_calib::survival::check(&StoreCatalog::new(&store), &b, enemy.as_deref(), level)
                .map_err(anyhow::Error::msg)?;
            println!("{}", serde_json::to_string_pretty(&v)?);
        }
        Cmd::Ability { name } => {
            let list = match store.ability(&name)? {
                Some(a) => vec![a],
                None => store.abilities_of(&name)?,
            };
            if list.is_empty() {
                bail!("no ability or Warframe named {name} (run `thicc sync` to import abilities)");
            }
            println!("{}", serde_json::to_string_pretty(&list)?);
        }
        Cmd::ResetRule { id } => {
            wf_calib::reset_rule(&store, &id)?;
            println!("{id}: back to {:?}", wf_engine::rules::status(&id));
        }
    }
    Ok(())
}

fn spread(s: &Spread) -> String {
    format!("{:>10}  ({} - {})", num1(s.median), num1(s.p10), num1(s.p90))
}

fn num1(v: f64) -> String {
    if v.abs() >= 100.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.2}")
    }
}

fn print_sim(r: &SimReport) {
    println!("{} — {}  ({} runs, seed {})", r.weapon, r.attack, r.runs, r.seed);
    let sc = &r.scenario;
    println!(
        "scenario: {:?}, level {}{}, {} s, distance {} m",
        sc.kind,
        sc.level,
        if sc.steel_path { " (Steel Path)" } else { "" },
        sc.duration,
        sc.distance
    );
    for e in &r.enemies {
        println!(
            "  {:<24} {}{}  health {}  shield {}  armor {}  overguard {}",
            e.name,
            e.faction,
            if e.eximus { " Eximus" } else { "" },
            num1(e.health),
            num1(e.shield),
            num1(e.armor),
            num1(e.overguard)
        );
    }
    println!("                         median     (10% - 90%)");
    println!("burst DPS         {}", spread(&r.burst_dps));
    println!("sustained DPS     {}", spread(&r.sustained_dps));
    println!("total damage      {}", spread(&r.total_damage));
    println!("kills             {}", spread(&r.kills));
    println!("kills / minute    {}", spread(&r.kills_per_minute));
    if let Some(c) = &r.clear_time {
        println!("clear time (s)    {}   cleared in {}% of runs", spread(c), num(r.cleared_share * 100.0));
    } else if r.scenario.kind != wf_sim::ScenarioKind::Dummy {
        println!("clear time        not cleared in {} s", r.scenario.duration);
    }
    for (k, v) in &r.time_to_kill {
        println!("TTK {:<13} {}", k, spread(v));
    }
    println!("damage by source:");
    for (k, v) in &r.damage_by_source {
        println!("  {:<15} {}", k, spread(v));
    }
    println!("accuracy          {}", spread(&r.accuracy));
    let a = &r.ammo;
    println!("shots             {}", spread(&a.shots));
    println!("rounds used       {}", spread(&a.rounds_used));
    println!("rounds picked up  {}", spread(&a.rounds_picked_up));
    println!("reloads           {}", spread(&a.reloads));
    if a.out_of_ammo_share > 0.0 {
        println!("out of ammo in {}% of runs", num(a.out_of_ammo_share * 100.0));
    }
    if let Some(w) = &r.weapons {
        for (k, v) in &w.by_weapon {
            println!("weapon {k:<10} damage {}  share {}", spread(&v.damage), spread(&v.share));
            println!("  kills {}  shots {}  held {}", spread(&v.kills), spread(&v.shots), spread(&v.held));
        }
        println!("swaps             {}", spread(&w.swaps));
    }
    if let Some(c) = &r.combo {
        println!("combo peak        {}", spread(&c.peak));
        println!("combo mult avg    {}", spread(&c.multiplier_avg));
    }
    if let Some(e) = &r.enemies_per_swing {
        println!("enemies per swing {}", spread(e));
    }
    if let Some(h) = &r.heavy {
        println!("heavy attacks     {}", spread(&h.count));
        println!("heavy combo mult  {}", spread(&h.multiplier_avg));
        println!("heavy dmg share   {}", spread(&h.damage_share));
    }
    let casts = r.frame.as_ref().map(|f| f.casts.clone()).unwrap_or_default();
    for (k, v) in &r.buff_uptime {
        println!("uptime {:<10} {}", k, spread(v));
        if casts.contains_key(k) {
            continue;
        }
        if let Some(st) = r.buff_stacks.get(k) {
            println!("  avg stacks      {}", spread(st));
        }
    }
    if let Some(f) = &r.frame {
        for (k, v) in &f.casts {
            println!("casts {:<11} {}", k, spread(v));
        }
        println!("energy spent      {}", spread(&f.energy_spent));
        println!("channel drops     {}", spread(&f.channel_drops));
        println!("waiting on energy {} s", spread(&f.energy_wait));
        for (k, v) in &f.enemy_events {
            println!("{k:<17} {}", spread(v));
        }
        if !f.abilities.is_empty() {
            println!("abilities");
            for (k, v) in &f.abilities {
                println!("  {k:<30} {}", spread(v));
            }
        }
    }
    if let Some(s) = &r.survival {
        let d = &s.defense;
        println!(
            "survival          {}% of runs   (health {}, shield {}, armor {}, EHP {})",
            num(s.survival_chance * 100.0),
            num1(d.health),
            num1(d.shield),
            num1(d.armor),
            num1(s.ehp)
        );
        if let Some(t) = &s.time_to_death {
            println!("time to death (s) {}", spread(t));
            if s.survival_chance < 0.5 {
                println!(
                    "                  cheeks clapped at {} s in {}% of runs",
                    num1(t.median),
                    num((1.0 - s.survival_chance) * 100.0)
                );
            }
        }
        println!("damage taken      {}", spread(&s.damage_taken));
        println!("incoming DPS      {}", spread(&s.incoming_dps));
        println!("lowest health     {}", spread(&s.lowest_health));
        println!("enemy attacks     {}", spread(&s.enemy_attacks));
        println!("hits taken        {}", spread(&s.hits_taken));
        println!("  blocked         {}", spread(&s.hits_blocked));
        println!("shield gates      {}", spread(&s.shield_gates));
        if s.disarmed.median > 0.0 || s.disarmed.p90 > 0.0 {
            println!("attacks disarmed  {}", spread(&s.disarmed));
        }
        for (k, g) in &s.attackers {
            let burst = match (g.melee, g.burst) {
                (true, _) => String::new(),
                (false, 0) => ", fires until empty".into(),
                (false, b) => format!(", bursts of {b}"),
            };
            println!(
                "  {k}: {} {} per hit x{} every {} s{}{}{}, status {}%",
                g.attack,
                num1(g.other + g.toxin),
                g.pellets,
                num(g.interval),
                g.weapon.as_ref().map(|w| format!(" ({w})")).unwrap_or_default(),
                if g.melee { ", melee" } else { "" },
                burst,
                num(g.status_chance * 100.0)
            );
        }
    }
    if let Some(i) = &r.incoming {
        println!("incoming (compare with the game; rates from spawn to the end or to being downed)");
        println!("  shots/enemy/10s {}", spread(&i.shots_per_enemy_10s));
        for (k, n) in &i.model_shots_10s {
            println!("    {k}: {} shots in 10 s of open fire from the first shot (model)", num1(*n));
        }
        println!("  bursts/enemy/10s {}", spread(&i.bursts_per_enemy_10s));
        println!("  hits/10s        {}", spread(&i.hits_per_10s));
        println!("  hit share       {}", spread(&i.hit_share));
        println!("  damage per hit  {}", spread(&i.damage_per_hit));
        match &i.time_to_down {
            Some(t) => println!("  time to down    {}   downed in {}% of runs", spread(t), num(i.downed_share * 100.0)),
            None => println!("  time to down    never downed"),
        }
        println!("  shot distance   {} m", spread(&i.shot_distance));
        println!("  reloads         {}   cover pauses {}", spread(&i.reloads), spread(&i.cover_pauses));
        for (k, p) in &i.procs {
            let per = i.procs_per_10s.get(k).map(|x| num1(x.median)).unwrap_or_default();
            let dmg = i.status_damage.get(k).filter(|d| d.p90 > 0.0).map(|d| format!(", damage {}", spread(d)));
            println!("  {k:<9} procs  {}   ({per}/10s){}", spread(p), dmg.unwrap_or_default());
        }
        if i.status_damage_share.p90 > 0.0 {
            println!("  status share of damage taken {}", spread(&i.status_damage_share));
        }
        if i.energy_drained.p90 > 0.0 {
            println!("  energy drained  {}", spread(&i.energy_drained));
        }
    }
    if !r.timeline.is_empty() {
        let t: Vec<String> = r.timeline.iter().take(20).map(|d| num1(*d)).collect();
        println!("damage per second (median, first {} s): {}", t.len(), t.join(" "));
    }
    for line in &r.trace {
        println!("  {:>8.3}  {}", line.t, line.text);
    }
    for n in &r.notes {
        println!("note: {n}");
    }
    println!("rules used: {}", r.rules.used.len());
    for a in &r.rules.assumed {
        println!("  assumed {:<30} {}", a.id, a.statement);
    }
    match r.rules.assumed.len() {
        0 => {}
        1 => println!("this result ass-umes 1 rule (see above)"),
        n => println!("this result ass-umes {n} rules (see above)"),
    }
}

fn fmt_map(m: &wf_core::DamageMap) -> String {
    m.iter().map(|(k, v)| format!("{k} {}", num(*v))).collect::<Vec<_>>().join(", ")
}

/// Up to 4 decimals, trailing zeros trimmed.
fn num(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

fn pct(v: f64) -> String {
    format!("{}%", num(v * 100.0))
}

fn print_report(r: &HitReport) {
    let m = &r.modded;
    println!("{} / {}", r.weapon, r.attack);
    println!("  rounded damage per pellet: {} (scale {}/32)", fmt_map(&m.quantized), num(m.base_damage));
    if !m.elements_formed.is_empty() {
        println!("  combined: {}", m.elements_formed.join(", "));
    }
    println!(
        "  base damage +{}, faction +{}, per pellet {} ({})",
        pct(m.base_damage_bonus),
        pct(m.faction_bonus),
        num(m.total_per_pellet),
        fmt_map(&m.damage_per_pellet)
    );
    let co = &m.condition_overload;
    if co.bonus != 0.0 {
        println!(
            "  condition overload +{} ({:?}, based on {} of base){}",
            pct(co.bonus),
            co.behavior,
            pct(co.ratio),
            if co.applied { "" } else { ": not applied" }
        );
    }
    println!(
        "  arsenal total {}, multishot {}, crit {} x{} (base x{}), status {} ({} on target)",
        num(m.arsenal_total),
        num(m.multishot),
        pct(m.crit_chance),
        num(m.crit_multiplier),
        num(m.crit_multiplier_base),
        pct(m.status_chance),
        pct(m.status_chance_on_target)
    );
    println!(
        "  hit location: {:?} x{}{}",
        r.location.part,
        num(r.location.multiplier),
        if r.location.headcrit { ", headcrit" } else { "" }
    );
    println!("  per pellet by crit tier:");
    for t in &r.tiers {
        println!(
            "    tier {}  {:>7}  x{:<8} health {} (shows {}), shield {}, overguard {}",
            t.tier,
            pct(t.probability),
            num(t.crit_multiplier),
            num(t.damage.health),
            t.health_popup,
            num(t.damage.shield),
            num(t.damage.overguard)
        );
        for e in &t.extra_hits {
            println!("      + {} ({}): health {}", e.label, e.damage_type, num(e.damage.health));
        }
    }
    let e = &r.expected;
    println!(
        "  expected per shot: health {}, shield {} (+{} Toxin to health), overguard {}",
        num(e.per_shot.health),
        num(e.per_shot.shield),
        num(e.per_shot.shield_bypass),
        num(e.per_shot.overguard)
    );
    let s = &r.status;
    println!("  procs per shot {} ({} per pellet)", num(s.procs_per_shot), num(s.procs_per_pellet));
    for d in &s.dots {
        println!(
            "    {} DoT: {} ticks, health per proc {}, per shot {}",
            d.damage_type,
            d.ticks,
            num(d.per_proc),
            num(d.per_shot)
        );
    }
    if let Some(b) = &s.blast {
        println!(
            "    Blast: {} per expiry, {} per stack on detonation",
            num(b.expiry_per_proc),
            num(b.detonation_per_stack)
        );
    }
    println!(
        "  health per shot, direct + status: {} + {} = {}",
        num(e.per_shot.health),
        num(e.status_damage_per_shot),
        num(e.total_health_per_shot)
    );
    for (label, items) in
        [("inactive (no stacks given)", &r.inactive), ("not used by the hit", &r.unused), ("note", &r.notes)]
    {
        for i in items {
            println!("  {label}: {i}");
        }
    }
    if !r.rules.assumed.is_empty() {
        println!("  assumed rules:");
        for a in &r.rules.assumed {
            println!("    {}: {}", a.id, a.statement);
        }
    }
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

/// A realism preset name or JSON with overrides, with measured values
/// (`thicc measure`) for every field it does not set.
fn realism_of(store: &Store, player: &str) -> anyhow::Result<wf_sim::Realism> {
    let mut v = Some(if player.trim_start().starts_with('{') {
        serde_json::from_str::<serde_json::Value>(player)?
    } else {
        let _: Preset = serde_json::from_value(serde_json::Value::String(player.to_ascii_lowercase()))
            .map_err(|_| anyhow::anyhow!("unknown player preset {player:?}; use casual, good or perfect"))?;
        serde_json::Value::String(player.to_ascii_lowercase())
    });
    let filled = wf_calib::measured::overlay_stored(store, &mut v);
    if !filled.is_empty() {
        eprintln!("using measured realism values: {}", filled.join(", "));
    }
    let input: RealismInput = match v {
        Some(serde_json::Value::String(p)) => serde_json::from_value(serde_json::json!({ "preset": p }))?,
        Some(x) => serde_json::from_value(x)?,
        None => RealismInput::default(),
    };
    input.resolve().map_err(anyhow::Error::msg)
}
