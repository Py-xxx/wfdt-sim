//! `thicc-mcp`: the simulator as an MCP server over stdio.
//!
//! Usage: `thicc-mcp [--db data/wfsim.db]` (or `WFSIM_DB`). Run `thicc sync`
//! first so the database has game data.

use wf_mcp::{calib, catalog, frames, tools};

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{schemars, tool, tool_handler, tool_router, ErrorData, ServerHandler, ServiceExt};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tools::{Defaults, Out, SimArgs};
use wf_store::{JobStatus, Store};

struct State {
    db: PathBuf,
    /// The one connection that writes (jobs, runs, saved builds).
    writer: Mutex<Store>,
    cancels: Mutex<HashMap<i64, Arc<AtomicBool>>>,
}

#[derive(Clone)]
struct Server {
    state: Arc<State>,
    tool_router: ToolRouter<Self>,
}

fn reply(out: Out) -> Result<CallToolResult, ErrorData> {
    Ok(match out {
        Ok(v) => CallToolResult::success(vec![ContentBlock::text(v.to_string())]),
        Err(e) => CallToolResult::error(vec![ContentBlock::text(e)]),
    })
}

impl Server {
    /// Runs blocking work off the async runtime, on its own read-only connection.
    async fn read<F>(&self, f: F) -> Result<CallToolResult, ErrorData>
    where
        F: FnOnce(&State, &Store) -> Out + Send + 'static,
    {
        let state = self.state.clone();
        let out = tokio::task::spawn_blocking(move || {
            let store = tools::open(&state.db)?;
            f(&state, &store)
        })
        .await
        .unwrap_or_else(|e| Err(format!("internal error: {e}")));
        reply(out)
    }
}

// ---------------------------------------------------------------- parameters

fn d_limit() -> usize {
    20
}
fn d_runs() -> u32 {
    200
}
fn d_seed() -> u64 {
    1
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SearchItemsArgs {
    /// Part of a name, e.g. "pixia".
    query: String,
    /// weapon, mod, arcane, warframe, enemy or companion.
    #[serde(default)]
    kind: Option<String>,
    #[serde(default = "d_limit")]
    limit: usize,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct GetItemArgs {
    /// Exact name (case-insensitive) or uniqueName.
    name: String,
    #[serde(default)]
    kind: Option<String>,
    /// Full record with per-field sources and source conflicts.
    #[serde(default)]
    detail: bool,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SearchModsArgs {
    /// Only mods and arcanes this weapon can use.
    #[serde(default)]
    weapon: Option<String>,
    /// Text in the name or the max-rank effect, e.g. "multishot" or "On Kill".
    #[serde(default)]
    query: Option<String>,
    #[serde(default = "d_limit")]
    limit: usize,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SensitivityArgs {
    /// Build JSON or a saved build's name.
    build: Value,
    /// A scenario (see evaluate_build) to measure the simulated result; omit to measure one hit.
    #[serde(default)]
    scenario: Option<Value>,
    /// Target for the one-hit version (see compute_hit).
    #[serde(default)]
    target: Option<Value>,
    #[serde(default)]
    realism: Option<Value>,
    #[serde(default = "d_sens_runs")]
    runs: u32,
    #[serde(default = "d_seed")]
    seed: u64,
}

fn d_sens_runs() -> u32 {
    60
}

#[derive(Deserialize, schemars::JsonSchema)]
struct PlanTestArgs {
    /// A rule id to test (list_mechanics with status "testable" lists rules with alternatives).
    #[serde(default)]
    rule: Option<String>,
    /// The setup: build JSON or a saved name. Optional for rules with a built-in setup.
    #[serde(default)]
    build: Option<Value>,
    /// Simulacrum target, e.g. {"enemy": "Heavy Gunner", "level": 100, "statuses": {"corrosive": 3}}.
    #[serde(default)]
    target: Option<Value>,
    /// Optional scenario: the test then also simulates the fight (rules only the simulator uses, and
    /// fight readings such as hits taken, enemies per swing, companion attacks).
    #[serde(default)]
    scenario: Option<Value>,
    /// What to read: observable keys or prefixes, e.g. ["fight.survival.hits_taken",
    /// "fight.enemies_per_swing"]. Any 10–90% spread in a sim report is a `fight.<path>` key. Needed for a
    /// rule with no alternative (the test then checks the engine's own prediction).
    #[serde(default)]
    observe: Vec<String>,
    /// Realism for the simulated fight (preset name or JSON); perfect play when left out.
    #[serde(default)]
    realism: Option<Value>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct IncomingTestArgs {
    /// A build with a "frame", or a saved build's name. Its casts are ignored.
    build: Value,
    /// The enemy that shoots, e.g. "Lancer".
    enemy: String,
    /// Enemy level in the Simulacrum. Default 100.
    #[serde(default)]
    level: Option<f64>,
    /// Enemies for the time-to-down run. Default 3.
    #[serde(default)]
    count: Option<u32>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct RecordTestArgs {
    /// The test id from plan_test.
    test: i64,
    /// What was seen: [{"key": "dot.Slash.ticks", "value": 7}, {"key": "procs.Toxin.share", "value": 41,
    /// "samples": 100}, {"key": "arsenal.elements", "value": ["Viral"]}]. Keys come from the plan's observe list.
    observations: Value,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct MeasuredArgs {
    /// A realism field measured in the Simulacrum, e.g. "melee_arc" or "incoming_hit_rate". Leave out to list
    /// the stored values.
    #[serde(default)]
    field: Option<String>,
    /// The measured value (a number, or true/false for a switch).
    #[serde(default)]
    value: Option<Value>,
    /// What was measured and how: game patch, setup, number of tries.
    #[serde(default)]
    note: Option<String>,
    /// The test id from plan_test, if the value came from one.
    #[serde(default)]
    test: Option<i64>,
    /// Forget the field's measured value (the preset's estimate applies again).
    #[serde(default)]
    remove: bool,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ListTestsArgs {
    /// A rule id or weapon name.
    #[serde(default)]
    subject: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct NameArgs {
    /// An ability's name, or a Warframe's for its four abilities.
    name: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct FindSynergiesArgs {
    /// An item to find partners for: "Furis Incarnon", "arcane: Cascadia Flare", "cast: Null Star",
    /// "companion: Dorma Hound".
    #[serde(default)]
    item: Option<String>,
    /// A mechanic (tag): "proc:heat", "kill", "status_variety", "slow", "companion_hit", "armor_strip".
    #[serde(default)]
    mechanic: Option<String>,
    /// A build (JSON or saved name): its parts and links; with item/mechanic, its parts join the search.
    #[serde(default)]
    build: Option<Value>,
    /// Keep links through generic tags (damage buffs, Vulnerability, hits), true of most pairs.
    #[serde(default)]
    generic: bool,
    #[serde(default = "d_limit")]
    limit: usize,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ExplainSynergyArgs {
    /// A build (JSON or saved name) that has both parts.
    build: Value,
    /// Parts as "kind: name": "cast: Prismatic Gem", "companion: Dorma Hound", "arcane: Primary Frostbite",
    /// "mod: Galvanized Aptitude", "precept: Cat's Eye", "frame_arcane: ...", "carried: primary".
    a: String,
    b: String,
    /// As in evaluate_build (a saved scenario's name works).
    scenario: Value,
    #[serde(default)]
    realism: Option<Value>,
    #[serde(default = "d_runs")]
    runs: u32,
    #[serde(default = "d_seed")]
    seed: u64,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct AuditArgs {
    /// {"build": build or saved name, "scenario": ..., "realism": ..., "runs": 100, "seed": 1,
    ///  "pairs": [["cast: Roar", "arcane: Cascadia Flare"]] (default: every pair the tags link),
    ///  "all_pairs": false}
    request: Value,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct CompanionArgs {
    /// A build with a "companion", a saved build's name, or a companion's name.
    build: Value,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct FrameArgs {
    /// A build with a "frame", or a saved build's name.
    build: Value,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SurvivalArgs {
    /// A build with a "frame", or a saved build's name.
    build: Value,
    /// An enemy to check against (its damage per hit at `level`).
    #[serde(default)]
    enemy: Option<String>,
    /// Enemy level, Steel Path's +100 included (Steel Path adds no damage
    /// multiplier of its own). Default 100.
    #[serde(default)]
    level: Option<f64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct DraftScriptArgs {
    /// The ability the script implements.
    ability: String,
    /// Rhai source defining `fn on_cast(a)` (API in the tool description).
    source: String,
    /// What the script models and leaves out, and the wiki text it follows.
    #[serde(default)]
    note: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ScriptIdArgs {
    script: i64,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ListScriptsArgs {
    #[serde(default)]
    ability: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct TestIdArgs {
    test: i64,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct LimitArgs {
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct WatchArgs {
    /// How many of the newest update pages to read (1-5).
    #[serde(default)]
    pages: Option<usize>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct IdArgs {
    id: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ListMechanicsArgs {
    /// measured, wiki_stated, assumed, contradicted, needs_recheck, or testable (has alternatives).
    #[serde(default)]
    status: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ComputeHitArgs {
    /// Build: {"weapon": "Dex Pixia", "mods": ["Serration", ...], "arcanes": [...],
    /// "buffs": [...], "stacks": {"Galvanized Shot": 3}, "frame": {"warframe": "Titania",
    /// "mods": ["Intensify", ...], "shards": ["+10% Ability Strength"], "helminth": {"replaces": "Spellbind",
    /// "ability": "Roar"}, "casts": ["Roar", {"ability": "Razorwing", "mode": "channel"}, {"ability": "Reservoirs", "variant": "Haste"},
    /// {"ability": "Fractured Blast", "mode": "once"}]},
    /// "companion": {"name": "Adarza Kavat", "mods": ["Maul", "Bite", "Hunter Synergy"],
    /// "precepts": ["Cat's Eye", "Sharpened Claws"]} (robotic ones need "weapon"; beasts use their claws;
    /// a hound may add "core": "Adlet"|"Garmr"|"Raiju" and "bracket": "Cela"|"Urga"|"Zubb" for its body),
    /// "loadout": {"primary": {"weapon": "Braton Prime", "mods": [...]}, "secondary": {...}, "melee": {...},
    /// "archgun": {...}}, "rotation": [{"weapon": "melee", "within": 6}, {"weapon": "secondary", "loaded": true},
    /// {"weapon": "main"}]}, or a saved build's name. The frame sets Ability Strength (or give "ability_strength")
    /// and its casts' buffs. The calculator hits with "weapon"; a simulation swaps between it and the loadout's
    /// weapons by "rotation" (first step whose conditions hold; default: melee within 10 m, else "weapon"), each
    /// keeping its magazine. Combo Duration from every weapon (arch-gun too) sets the melee combo timer;
    /// "On Melee Kill" arcanes on guns count melee kills; "for Secondary Weapons" effects reach the secondary.
    /// A melee build (or the loadout's melee) with "heavy_at": N heavy-attacks whenever the combo count is at
    /// least N (0: every attack; Initial Combo builds), spending the combo for its multiplier.
    build: Value,
    /// {"enemy": "Heavy Gunner", "level": 200, "steel_path": true, "statuses": {"viral": 10}}
    /// or a raw Target (faction, armor, statuses, location). Omit for no target.
    #[serde(default)]
    target: Option<Value>,
    #[serde(default)]
    detail: bool,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct EvaluateArgs {
    /// Build JSON or a saved build's name (see compute_hit).
    build: Value,
    /// {"kind": "room"|"single_target"|"dummy", "level": 200, "steel_path": true,
    /// "enemies": [{"unit": "Heavy Gunner", "count": 15}], "duration": 120, "distance": 15, "spread": 5,
    /// "enemies_attack": true}. Enemies attack by default when the build has a "frame".
    /// Or the name of a scenario the user saved in the app's Settings.
    scenario: Value,
    /// Player preset ("casual", "good", "perfect") or {"preset": "good", "accuracy": 0.9, ...};
    /// enemies fire under an AI model (bursts, cover, aim by range); player_movement (share of time
    /// moving fast) spoils their aim, incoming_hit_rate and enemy_fire_share scale it (1 = as is),
    /// enemy_ai false gives steady fire. Omitted: the user's
    /// setting from the app, else "good" (results list what came from settings in from_settings).
    #[serde(default)]
    realism: Option<Value>,
    #[serde(default = "d_runs")]
    runs: u32,
    #[serde(default = "d_seed")]
    seed: u64,
    #[serde(default)]
    detail: bool,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct TraceArgs {
    build: Value,
    scenario: Value,
    #[serde(default)]
    realism: Option<Value>,
    /// Seconds of the fight to log event by event.
    #[serde(default)]
    seconds: Option<f64>,
    #[serde(default = "d_seed")]
    seed: u64,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct CompareArgs {
    /// Two or more builds (JSON or saved names), simulated with the same seed.
    builds: Vec<Value>,
    scenario: Value,
    #[serde(default)]
    realism: Option<Value>,
    #[serde(default = "d_runs")]
    runs: u32,
    #[serde(default = "d_seed")]
    seed: u64,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct OptimizeArgs {
    /// {"build": {weapon, ability_strength, buffs, arcanes, mods = mods to keep},
    ///  "scenario": {...}, "arcane_options": [["Secondary Enervate"], ...], "also": [scenarios],
    ///  "objective": "clear_time"|"time_to_kill"|"sustained_dps"|"burst_dps"|"kills_per_minute",
    ///  "exclude": [mod names], "capacity": 60, "max_forma": null, "simulate_top": 200, "runs": 100,
    ///  "analyze_top": 3, "return_top": 3, "seed": 1}.
    /// Loadout search: add "companions": [companion builds, or null for none] and/or
    /// "frames": [frame builds or null], and "beam": 3. The weapon is optimized first, then its best
    /// "beam" builds are simulated with each frame and companion (and again without the companion).
    /// "companion_search": {"precepts": true, "weapon_mods": true, "precept_slots": 10, "weapon_slots": 8,
    /// "budget": 80, "runs": 20} also searches each companion's mods by simulation (greedy, one mod a step);
    /// the searched companion joins the candidates and the result lists what was added.
    /// "frame_search": {"mods": true, "helminth": {"enabled": true, "keep": [abilities]}, "shards": true,
    /// "tauforged": true, "arcanes": true, "exclude": [], "capacity": 60, "max_forma": null, "budget": 500,
    /// "runs": 20, "rerank": 5} searches the first frame setup on the best weapon build: the Helminth
    /// ability (scripted subsumables, each in the slots worth trying), then mods (aura and Exilus slots,
    /// capacity 60 + aura, Forma as needed), arcanes and Archon Shards, one at a time (pairs when single
    /// ones stall), then a swap pass; only mods the engine reads, no augments. The frame needs "casts".
    /// The searched setup joins the candidates first; "frame_search" in the result says what was added,
    /// how the Helminth choices ranked and which subsumables have no script.
    /// "levels": [100, 200, 300] fights every candidate at each level: falling short of "min_survival"
    /// (default 0.95 with levels) at a level ranks lower, then the geometric mean across levels; each
    /// build lists its per-level values and survival.
    request: Value,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct JobArgs {
    id: i64,
    #[serde(default)]
    detail: bool,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ReplayArgs {
    /// A run id from evaluate_build or a finished optimize job's run.
    run_id: i64,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct QueryArgs {
    /// One read-only SQL statement. Tables: weapons, attacks, mods, mod_stats, warframes, enemies,
    /// field_provenance, conflicts, data_versions, builds, runs, jobs. `record` columns hold the full JSON.
    sql: String,
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SaveBuildArgs {
    name: String,
    build: Value,
    #[serde(default)]
    notes: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ManageBuildArgs {
    /// The saved build's name.
    name: String,
    /// "delete", "rename" (needs new_name), "favorite" or "unfavorite".
    action: String,
    #[serde(default)]
    new_name: Option<String>,
}

// ---------------------------------------------------------------- tools

#[tool_router]
impl Server {
    fn new(state: Arc<State>) -> Self {
        Server { state, tool_router: Self::tool_router() }
    }

    #[tool(description = "Find weapons, mods, arcanes, Warframes and enemies by part of their name.")]
    async fn search_items(&self, Parameters(a): Parameters<SearchItemsArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| tools::search_items(s, &a.query, a.kind.as_deref(), a.limit.clamp(1, 200))).await
    }

    #[tool(description = "One item's data by exact name: weapon attacks and stats, a mod's max-rank effect, \
        a Warframe or an enemy. detail=true adds every field's source and any source conflicts.")]
    async fn get_item(&self, Parameters(a): Parameters<GetItemArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| tools::get_item(s, &a.name, a.kind.as_deref(), a.detail)).await
    }

    #[tool(description = "Mods and arcanes, optionally only those a weapon can use, filtered by text in the \
        name or effect. Shows drain, polarity and the max-rank effect.")]
    async fn search_mods(&self, Parameters(a): Parameters<SearchModsArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| tools::search_mods(s, a.query.as_deref(), a.weapon.as_deref(), a.limit.clamp(1, 300)))
            .await
    }

    #[tool(description = "One mechanics rule: statement, status (measured, wiki_stated, assumed), the wiki \
        revision it comes from, and what would settle it.")]
    async fn get_mechanic(&self, Parameters(a): Parameters<IdArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| tools::get_mechanic(s, &a.id)).await
    }

    #[tool(description = "All mechanics rules the engine uses, optionally only one status.")]
    async fn list_mechanics(&self, Parameters(a): Parameters<ListMechanicsArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| tools::list_mechanics(s, a.status.as_deref())).await
    }

    #[tool(description = "Damage of one hit of a build against a target, per crit tier and on average, with \
        status procs and DoTs. Conditional mods count only with the stacks given in build.stacks.")]
    async fn compute_hit(&self, Parameters(a): Parameters<ComputeHitArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| tools::compute_hit(s, &a.build, &a.target, a.detail)).await
    }

    #[tool(description = "Simulate a build in a scenario many times (median and 10-90% range): clear time or \
        time to kill, DPS, kills, uptime of triggered mods and arcanes. With a Warframe in the build, enemies \
        shoot back: survival chance, time to death, damage taken, shield gates. The run is saved for replay.")]
    async fn evaluate_build(&self, Parameters(mut a): Parameters<EvaluateArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, s| {
            let mut d = Defaults::default();
            d.realism(s, &mut a.realism);
            d.scenario(s, &mut a.scenario)?;
            let args = SimArgs {
                build: a.build,
                scenario: a.scenario,
                realism: a.realism,
                runs: a.runs,
                seed: a.seed,
                trace: 0.0,
            };
            d.mark(tools::evaluate_build(&st.writer, s, &args, a.detail))
        })
        .await
    }

    #[tool(description = "One simulated fight logged event by event (shots, hits, procs, kills) for the first \
        seconds, to check what the simulator does.")]
    async fn simulate_trace(&self, Parameters(mut a): Parameters<TraceArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| {
            let mut d = Defaults::default();
            d.realism(s, &mut a.realism);
            d.scenario(s, &mut a.scenario)?;
            let args = SimArgs {
                build: a.build,
                scenario: a.scenario,
                realism: a.realism,
                runs: 1,
                seed: a.seed,
                trace: a.seconds.unwrap_or(5.0).clamp(0.1, 60.0),
            };
            d.mark(tools::simulate_trace(s, &args))
        })
        .await
    }

    #[tool(description = "Simulate several builds in the same scenario with the same seed and rank them \
        (with survival chance and time to death when the builds have a Warframe).")]
    async fn compare_builds(&self, Parameters(mut a): Parameters<CompareArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| {
            let mut d = Defaults::default();
            d.realism(s, &mut a.realism);
            d.scenario(s, &mut a.scenario)?;
            d.mark(tools::compare_builds(s, &a.builds, &a.scenario, &a.realism, a.runs, a.seed))
        })
        .await
    }

    #[tool(description = "What each mod and arcane of a build is worth in a scenario: the share of performance \
        kept without it (same seed), plus uptimes and average stacks.")]
    async fn explain_build(&self, Parameters(mut a): Parameters<EvaluateArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| {
            let mut d = Defaults::default();
            d.realism(s, &mut a.realism);
            d.scenario(s, &mut a.scenario)?;
            let args = SimArgs {
                build: a.build,
                scenario: a.scenario,
                realism: a.realism,
                runs: a.runs.min(400),
                seed: a.seed,
                trace: 0.0,
            };
            d.mark(tools::explain_build(s, &args))
        })
        .await
    }

    #[tool(description = "Start a build search as a job (usually 10-60 s): legal mod sets screened with the hit \
        calculator, the best simulated and ranked, the top analyzed. With a Warframe in the build, builds that \
        keep the player alive in min_survival of runs (default: the user's survival target set in the app, else \
        0.95; null turns it off) rank first. Left-out realism and scenario names follow the user's settings. Returns a \
        job id for job_status/job_result.")]
    async fn optimize(&self, Parameters(a): Parameters<OptimizeArgs>) -> Result<CallToolResult, ErrorData> {
        let state = self.state.clone();
        let out = tokio::task::spawn_blocking(move || start_optimize(state, a.request))
            .await
            .unwrap_or_else(|e| Err(format!("internal error: {e}")));
        reply(out)
    }

    #[tool(description = "A companion's body as the fight builds it (health, shields, armor with Link and \
        stat mods, regeneration, recovery time), its weapon's modded hit (Hunter Synergy included when the \
        build has a primary), the share of its fire rate it attacks at, whether its weapon attacks (a sentinel \
        needs Assault Mode) and how far, and each precept's support: simulated, partly simulated (and what \
        not), no effect in a fight, or not simulated (and why). Give a build with a \"companion\" or just a \
        companion's name.")]
    async fn companion_stats(&self, Parameters(a): Parameters<CompanionArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| tools::companion_stats(s, &a.build)).await
    }

    #[tool(description = "Synergy candidates without fighting: what links to an item (abilities, arcanes, \
        companions that use what it produces or produce what it uses), who produces and uses a mechanic \
        (proc:heat, kill, slow, status_variety), or the links inside a build. Links come from tags derived from \
        the data plus a few wiki-sourced hand tags; parts the engine can't simulate say so.")]
    async fn find_synergies(&self, Parameters(a): Parameters<FindSynergiesArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| {
            wf_mcp::synergy::find(
                s,
                a.item.as_deref(),
                a.mechanic.as_deref(),
                a.build.as_ref(),
                a.generic,
                a.limit.clamp(1, 200),
            )
        })
        .await
    }

    #[tool(description = "Measure one pair in a build: the build, without A, without B and without both, on \
        the same seeds. synergy_pct > 0: worth more together; < 0: an anti-synergy. Says whether the value \
        stands out from the noise, which link connects them, and each part's own worth.")]
    async fn explain_synergy(
        &self,
        Parameters(mut a): Parameters<ExplainSynergyArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| {
            let mut d = Defaults::default();
            d.realism(s, &mut a.realism);
            d.scenario(s, &mut a.scenario)?;
            let b = tools::build_arg(s, &a.build)?;
            let sc = tools::scenario_arg(&a.scenario)?;
            let realism = tools::realism_arg(&a.realism)?;
            let (pa, pb) = (wf_synergy::Part::parse(&a.a)?, wf_synergy::Part::parse(&a.b)?);
            let cat = wf_mcp::catalog::StoreCatalog::new(s);
            let req = wf_synergy::measure::Request {
                build: &b,
                scenario: &sc,
                objective: None,
                realism: &realism,
                runs: a.runs.clamp(5, 1000),
                seed: a.seed,
            };
            let r = wf_synergy::measure::explain(&cat, &cat, &req, &pa, &pb)?;
            let assumed = r.assumed.iter().cloned().collect();
            d.mark(Ok(tools::envelope(s, wf_mcp::synergy::report_view(&r, false), &assumed, &r.notes)))
        })
        .await
    }

    #[tool(description = "Audit a loadout as a job (usually 5-60 s): each part's own worth (the loadout with \
        and without it) and the value of every pair its tags link, from matched fights; flags anti-synergies \
        and parts worth nothing. Returns a job id for job_status/job_result.")]
    async fn audit_loadout(&self, Parameters(a): Parameters<AuditArgs>) -> Result<CallToolResult, ErrorData> {
        let state = self.state.clone();
        let out = tokio::task::spawn_blocking(move || start_audit(state, a.request))
            .await
            .unwrap_or_else(|e| Err(format!("internal error: {e}")));
        reply(out)
    }

    #[tool(description = "A job's status, stage, progress and best builds so far.")]
    async fn job_status(&self, Parameters(a): Parameters<JobArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, _| {
            let job = st.writer.lock().map_err(|e| e.to_string())?.job(a.id).map_err(|e| e.to_string())?;
            let j = job.ok_or_else(|| format!("no job {}", a.id))?;
            Ok(json!({"id": j.id, "kind": j.kind, "status": j.status, "stage": j.stage, "progress": j.progress,
                      "partial": j.partial, "error": j.error, "started_at": j.started_at, "finished_at": j.finished_at}))
        })
        .await
    }

    #[tool(description = "A finished job's result. Compact by default; detail=true for everything.")]
    async fn job_result(&self, Parameters(a): Parameters<JobArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, s| {
            let job = st.writer.lock().map_err(|e| e.to_string())?.job(a.id).map_err(|e| e.to_string())?;
            let j = job.ok_or_else(|| format!("no job {}", a.id))?;
            if !j.status.finished() {
                return Err(format!("job {} is {} ({:.0}%)", j.id, j.status.as_str(), j.progress * 100.0));
            }
            let r = j
                .result
                .ok_or_else(|| format!("job {} {}: {}", j.id, j.status.as_str(), j.error.unwrap_or_default()))?;
            let assumed = r["assumed"]
                .as_array()
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default();
            let notes: Vec<String> = serde_json::from_value(r["notes"].clone()).unwrap_or_default();
            let mut v = if a.detail { r } else { tools::compact_opt(&r) };
            v["job"] = json!(j.id);
            Ok(tools::envelope(s, v, &assumed, &notes))
        })
        .await
    }

    #[tool(description = "Stop a running job.")]
    async fn cancel_job(&self, Parameters(a): Parameters<JobArgs>) -> Result<CallToolResult, ErrorData> {
        let found = self.state.cancels.lock().ok().and_then(|m| m.get(&a.id).cloned());
        reply(match found {
            Some(flag) => {
                flag.store(true, Ordering::Relaxed);
                Ok(json!({"job": a.id, "cancelling": true}))
            }
            None => Err(format!("job {} is not running here", a.id)),
        })
    }

    #[tool(description = "Re-run a saved run with the same input and seed, and say whether the result matches \
        and whether the game data changed since.")]
    async fn replay(&self, Parameters(a): Parameters<ReplayArgs>) -> Result<CallToolResult, ErrorData> {
        let state = self.state.clone();
        let out = tokio::task::spawn_blocking(move || replay(state, a.run_id))
            .await
            .unwrap_or_else(|e| Err(format!("internal error: {e}")));
        reply(out)
    }

    #[tool(
        description = "Data version, item counts, and how many mechanics rules are measured, wiki-stated or assumed."
    )]
    async fn data_status(&self) -> Result<CallToolResult, ErrorData> {
        self.read(|_, s| tools::data_status(s)).await
    }

    #[tool(description = "Run one read-only SQL query on the game data (at most 500 rows, 5 s).")]
    async fn query_data(&self, Parameters(a): Parameters<QueryArgs>) -> Result<CallToolResult, ErrorData> {
        let db = self.state.db.clone();
        let out =
            tokio::task::spawn_blocking(move || tools::query_data(&db, &a.sql, a.limit.unwrap_or(100).clamp(1, 500)))
                .await
                .unwrap_or_else(|e| Err(format!("internal error: {e}")));
        reply(out)
    }

    #[tool(description = "Save a build under a name; tools that take a build accept the name.")]
    async fn save_build(&self, Parameters(a): Parameters<SaveBuildArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, s| {
            let b = tools::build_arg(s, &a.build)?;
            wf_engine::resolve(&catalog::StoreCatalog::new(s), &b)?;
            let v = serde_json::to_value(&b).map_err(|e| e.to_string())?;
            let saved = st
                .writer
                .lock()
                .map_err(|e| e.to_string())?
                .save_build(&a.name, &b.weapon, &v, a.notes.as_deref())
                .map_err(|e| e.to_string())?;
            Ok(json!({"saved": saved.name, "weapon": saved.weapon}))
        })
        .await
    }

    #[tool(description = "Delete, rename, favourite or unfavourite a saved build. Delete only when the user asks.")]
    async fn manage_build(&self, Parameters(a): Parameters<ManageBuildArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, _| {
            let w = st.writer.lock().map_err(|e| e.to_string())?;
            let missing = || format!("no saved build named {:?}", a.name);
            match a.action.as_str() {
                "delete" => {
                    w.delete_build(&a.name).map_err(|e| e.to_string())?.then_some(()).ok_or_else(missing)?;
                    Ok(json!({"deleted": a.name}))
                }
                "rename" => {
                    let to = a.new_name.as_deref().ok_or("rename needs new_name")?;
                    let b = w.rename_build(&a.name, to).map_err(|e| e.to_string())?;
                    Ok(json!({"renamed": a.name, "to": b.name}))
                }
                "favorite" | "unfavorite" => {
                    let on = a.action == "favorite";
                    w.set_build_favorite(&a.name, on).map_err(|e| e.to_string())?.then_some(()).ok_or_else(missing)?;
                    Ok(json!({"name": a.name, "favorite": on}))
                }
                x => Err(format!("unknown action {x:?}: delete, rename, favorite or unfavorite")),
            }
        })
        .await
    }

    #[tool(description = "How much a result depends on unconfirmed rules: reruns the build (same seed) with each \
        rule it used switched to its alternative readings and reports the change. With a scenario it measures the \
        simulated objective; without, one hit's damage per shot.")]
    async fn sensitivity(&self, Parameters(mut a): Parameters<SensitivityArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| {
            let mut d = Defaults::default();
            d.realism(s, &mut a.realism);
            if let Some(sc) = &mut a.scenario {
                d.scenario(s, sc)?;
            }
            d.mark(calib::sensitivity(s, &a.build, &a.scenario, &a.target, &a.realism, a.runs, a.seed))
        })
        .await
    }

    #[tool(description = "Plan a Simulacrum test. For a rule: a setup (built in, or the build and target given), \
        steps, what to read on screen, and the number each reading of the rule predicts, keeping only what tells \
        them apart. For a build: the engine's predictions for the arsenal and damage numbers. Saved as a test id.")]
    async fn plan_test(&self, Parameters(a): Parameters<PlanTestArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, s| {
            let req = calib::PlanRequest {
                rule: a.rule,
                build: a.build,
                target: a.target,
                scenario: a.scenario,
                observe: a.observe,
                realism: a.realism,
            };
            calib::plan_test(&st.writer, s, req)
        })
        .await
    }

    #[tool(description = "Plan a Simulacrum test of the damage a Warframe takes: shield and health lost per \
        enemy hit, the enemy's shots in 10 s, and time to be downed against a group with no abilities, with one \
        prediction per realism preset. Checks enemy damage scaling and fire timing, and picks the preset whose \
        incoming fire fits. Saved as a test id for record_test.")]
    async fn plan_incoming_test(
        &self,
        Parameters(a): Parameters<IncomingTestArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, s| {
            calib::plan_incoming_test(&st.writer, s, &a.build, &a.enemy, a.level.unwrap_or(100.0), a.count.unwrap_or(3))
        })
        .await
    }

    #[tool(description = "Record what was seen for a planned test. Convert the user's words into observations \
        keyed like the plan. The engine judges which reading fits: one alone fits -> the rule becomes measured \
        (an alternative is adopted as the engine's default); none fits -> contradicted; several -> inconclusive.")]
    async fn record_test(&self, Parameters(a): Parameters<RecordTestArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, s| calib::record_test(&st.writer, s, a.test, a.observations)).await
    }

    #[tool(description = "Realism values measured in the Simulacrum (game behaviour such as melee_arc or \
        incoming_hit_rate). With field and value: store a measured value with a note; every fight then uses it \
        unless the request sets the field itself (results list it under from_settings as \"measured <field>\"). \
        With remove: forget it. With nothing: list them.")]
    async fn measured_values(&self, Parameters(a): Parameters<MeasuredArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, s| calib::measured_values(&st.writer, s, a.field, a.value, a.note, a.test, a.remove)).await
    }

    #[tool(description = "Tests planned and recorded, newest first, optionally for one rule or weapon.")]
    async fn list_tests(&self, Parameters(a): Parameters<ListTestsArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| calib::list_tests(s, a.subject.as_deref(), a.limit.unwrap_or(50).clamp(1, 500))).await
    }

    #[tool(description = "One test in full: plan, observations and verdict.")]
    async fn get_test(&self, Parameters(a): Parameters<TestIdArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| calib::get_test(s, a.test)).await
    }

    #[tool(description = "Stored runs whose results may be out of date: a rule they used was measured, \
        changed reading, contradicted or flagged by patch notes since, or the game data changed.")]
    async fn stale_results(&self, Parameters(a): Parameters<LimitArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| calib::stale_results(s, a.limit.unwrap_or(100).clamp(1, 1000))).await
    }

    #[tool(description = "Read the newest updates' patch notes on the wiki and flag the rules that new balance \
        or mechanics lines mention as needing a re-check. The first run records a baseline.")]
    async fn watch_patches(&self, Parameters(a): Parameters<WatchArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, s| calib::watch_patches(&st.writer, s, a.pages.unwrap_or(2))).await
    }

    #[tool(description = "Clear what tests and patch notes set on a rule, back to the registry's status.")]
    async fn reset_rule(&self, Parameters(a): Parameters<IdArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, s| calib::reset_rule(&st.writer, s, &a.id)).await
    }

    #[tool(description = "An ability's numbers from its wiki article (per rank, the stat that scales each, \
        Helminth values where stated) and the script that implements it; or a Warframe's four.")]
    async fn get_ability(&self, Parameters(a): Parameters<NameArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| frames::get_ability(s, &a.name)).await
    }

    #[tool(description = "A build's Warframe: Ability Strength, Duration, Range, Efficiency, energy and \
        where each comes from, and what each planned cast does (cost, drain, cast time, buffs).")]
    async fn frame_stats(&self, Parameters(a): Parameters<FrameArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| frames::frame_stats(s, &a.build)).await
    }

    #[tool(description = "Quick survivability check without a fight: a Warframe build's health, shields, \
        armor, effective HP (with and without its defensive casts up), shield gate and recharge; with an \
        enemy and level, its damage per hit and hits to break shields and to kill. For survival in a fight \
        (time to death, survival chance) use evaluate_build: enemies attack a build with a frame.")]
    async fn survival(&self, Parameters(a): Parameters<SurvivalArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| frames::survival(s, &a.build, a.enemy.as_deref(), a.level.unwrap_or(100.0))).await
    }

    #[tool(description = "Write a script for an ability that has none, or a better one. Saved as a draft and \
        validated at once (compiles; runs at plain stats, a strength/duration build, low duration and range, \
        and as a Helminth ability). Read the article with get_ability first. Script API:\n\
        fn on_cast(a): a.value(label) scaled by its stat (fractions for %), a.raw(label), a.has(label), \
        a.strength/duration/range/efficiency/helminth; a.buff(kind, value, seconds) with kind base_damage | \
        faction | multiplier | multishot | fire_rate | crit_chance | crit_damage | status_chance | \
        element:<Type> | extra_hit:<Type> | vulnerability; a.channel(weapon); a.cast_time(s); \
        a.refreshable(); a.energy_multiplier(x, s); a.placed(); a.variant; enemies: a.mark(#{seconds, radius, \
        vulnerability, explosion, sparks, growth, immobilize, wave_start, wave_speed}), a.strike(#{hits, radius, procs}), \
        a.pulse(#{hit, every, targets, radius, seconds, count, status_chance}), a.beam(#{hits, every, seconds, procs}); \
        a.rule(id); a.note(text). list_scripts gives the full API.")]
    async fn draft_script(&self, Parameters(a): Parameters<DraftScriptArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, s| frames::draft_script(&st.writer, s, &a.ability, &a.source, a.note.as_deref())).await
    }

    #[tool(description = "Validate a stored script again (after the ability's data changed).")]
    async fn validate_script(&self, Parameters(a): Parameters<ScriptIdArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, s| frames::validate_script(&st.writer, s, a.script)).await
    }

    #[tool(description = "Make a validated script the one simulations use for its ability (over the built-in \
        one); the previous promoted version is retired.")]
    async fn promote_script(&self, Parameters(a): Parameters<ScriptIdArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |st, s| frames::promote_script(&st.writer, s, a.script)).await
    }

    #[tool(description = "Scripts: those stored (drafts, validated, promoted, retired), the ones in use per \
        ability (built-in or promoted), and the full script API.")]
    async fn list_scripts(&self, Parameters(a): Parameters<ListScriptsArgs>) -> Result<CallToolResult, ErrorData> {
        self.read(move |_, s| frames::list_scripts(s, a.ability.as_deref())).await
    }

    #[tool(description = "List saved builds.")]
    async fn list_builds(&self) -> Result<CallToolResult, ErrorData> {
        self.read(|st, _| {
            let all = st.writer.lock().map_err(|e| e.to_string())?.saved_builds().map_err(|e| e.to_string())?;
            Ok(json!({"builds": all}))
        })
        .await
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("dummythicc", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Warframe build simulator on real game data (Public Export + wiki). Look items up with \
                 search_items/get_item/search_mods; one hit with compute_hit; fights with evaluate_build, \
                 compare_builds, explain_build, simulate_trace; searches with optimize (a job: poll job_status, \
                 then job_result). Every result carries the data version, a confidence level and the assumed \
                 rules it relies on: say which conclusions depend on assumptions (get_mechanic explains each).",
            )
    }
}

// ---------------------------------------------------------------- jobs

fn start_optimize(state: Arc<State>, mut request: Value) -> Out {
    let store = tools::open(&state.db)?;
    let mut d = Defaults::default();
    d.request(&store, &mut request)?;
    let loadout = ["companions", "frames", "companion_search", "frame_search", "levels"]
        .iter()
        .any(|k| request.get(*k).is_some_and(|v| !v.is_null()));
    let lreq: wf_opt::LoadoutRequest = serde_json::from_value(request.clone()).map_err(|e| format!("request: {e}"))?;
    let req = lreq.weapon.clone();
    // Fail fast on a bad build or scenario.
    wf_engine::resolve(&catalog::StoreCatalog::new(&store), &req.build)?;
    for c in lreq.companions.iter().flatten() {
        let b = wf_engine::Build { companion: Some(c.clone()), ..req.build.clone() };
        wf_engine::resolve(&catalog::StoreCatalog::new(&store), &b)?;
    }
    let dv = store.latest_data_version().ok().flatten().map(|d| d.id);
    let id = state
        .writer
        .lock()
        .map_err(|e| e.to_string())?
        .create_job("optimize", &request, dv)
        .map_err(|e| e.to_string())?;
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancels.lock().map_err(|e| e.to_string())?.insert(id, cancel.clone());
    let st = state.clone();
    std::thread::spawn(move || {
        let w = |f: &dyn Fn(&Store) -> anyhow::Result<()>| {
            if let Ok(s) = st.writer.lock() {
                let _ = f(&s);
            }
        };
        w(&|s| s.job_started(id));
        let outcome = (|| -> Result<Value, String> {
            let store = tools::open(&st.db)?;
            let cat = catalog::StoreCatalog::new(&store);
            let last = Mutex::new(Instant::now());
            let progress = |p: wf_opt::Progress| {
                let due = p.partial.is_some() || last.lock().map(|l| l.elapsed().as_millis() > 500).unwrap_or(true);
                if due {
                    if let Ok(mut l) = last.lock() {
                        *l = Instant::now();
                    }
                    w(&|s| s.job_progress(id, p.stage, p.fraction, p.partial.as_ref()));
                }
            };
            if loadout {
                let r = wf_opt::optimize_loadout(&cat, &lreq, &progress, &cancel)?;
                let mut v = serde_json::to_value(&r).map_err(|e| e.to_string())?;
                // The same shape as a weapon search: "builds" are the combinations.
                if let Some(o) = v.as_object_mut() {
                    let combos = o.remove("combinations").unwrap_or_default();
                    let mut assumed: std::collections::BTreeSet<String> = o["weapon_search"]["assumed"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect();
                    for c in combos.as_array().into_iter().flatten() {
                        assumed.extend(
                            c["assumed"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)),
                        );
                    }
                    o.insert("builds".into(), combos);
                    o.insert("assumed".into(), json!(assumed));
                }
                return Ok(v);
            }
            let r = wf_opt::optimize(&cat, &req, &progress, &cancel)?;
            serde_json::to_value(&r).map_err(|e| e.to_string())
        })();
        match outcome {
            Ok(v) => {
                let head = json!({
                    "best": v["builds"][0]["build"], "value": v["builds"][0]["value"], "objective": v["objective"],
                });
                w(&|s| {
                    let run =
                        s.record_run("optimize", &request, Some(req.seed), dv, tools::ENGINE, &head, None, Some(id))?;
                    let used: Vec<&str> =
                        v["assumed"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                    s.record_run_rules(run, &used)?;
                    s.job_finished(id, JobStatus::Done, Some(&v), None)
                });
            }
            Err(e) => {
                let status = if cancel.load(Ordering::Relaxed) { JobStatus::Cancelled } else { JobStatus::Failed };
                w(&|s| s.job_finished(id, status, None, Some(&e)));
            }
        }
        if let Ok(mut m) = st.cancels.lock() {
            m.remove(&id);
        }
    });
    d.mark(Ok(json!({"job": id, "status": "running", "poll": "job_status, then job_result"})))
}

#[derive(Deserialize)]
struct AuditRequest {
    build: Value,
    scenario: Value,
    #[serde(default)]
    realism: Option<Value>,
    #[serde(default = "d_runs")]
    runs: u32,
    #[serde(default = "d_seed")]
    seed: u64,
    #[serde(default)]
    pairs: Vec<(String, String)>,
    #[serde(default)]
    all_pairs: bool,
}

fn start_audit(state: Arc<State>, mut request: Value) -> Out {
    let store = tools::open(&state.db)?;
    let mut d = Defaults::default();
    if let Some(r) = request.get_mut("realism") {
        let mut v = Some(r.take());
        d.realism(&store, &mut v);
        *r = v.unwrap_or(Value::Null);
    } else {
        let mut v = None;
        d.realism(&store, &mut v);
        request["realism"] = v.unwrap_or(Value::Null);
    }
    if let Some(sc) = request.get_mut("scenario") {
        d.scenario(&store, sc)?;
    }
    let req: AuditRequest = serde_json::from_value(request.clone()).map_err(|e| format!("request: {e}"))?;
    // The build is stored resolved to JSON, so the app can match audits to saved builds by name.
    let build = tools::build_arg(&store, &req.build)?;
    let scenario = tools::scenario_arg(&req.scenario)?;
    let realism = tools::realism_arg(&req.realism)?;
    let pairs = req
        .pairs
        .iter()
        .map(|(a, b)| Ok((wf_synergy::Part::parse(a)?, wf_synergy::Part::parse(b)?)))
        .collect::<Result<Vec<_>, String>>()?;
    wf_engine::resolve(&catalog::StoreCatalog::new(&store), &build)?;
    let all_pairs = req.all_pairs;
    let dv = store.latest_data_version().ok().flatten().map(|d| d.id);
    let id =
        state.writer.lock().map_err(|e| e.to_string())?.create_job("audit", &request, dv).map_err(|e| e.to_string())?;
    let cancel = Arc::new(AtomicBool::new(false));
    state.cancels.lock().map_err(|e| e.to_string())?.insert(id, cancel.clone());
    let st = state.clone();
    std::thread::spawn(move || {
        let w = |f: &dyn Fn(&Store) -> anyhow::Result<()>| {
            if let Ok(s) = st.writer.lock() {
                let _ = f(&s);
            }
        };
        w(&|s| s.job_started(id));
        let outcome = (|| -> Result<Value, String> {
            let store = tools::open(&st.db)?;
            let cat = catalog::StoreCatalog::new(&store);
            let req = wf_synergy::measure::Request {
                build: &build,
                scenario: &scenario,
                objective: None,
                realism: &realism,
                runs: req.runs.clamp(5, 1000),
                seed: req.seed,
            };
            let progress = |f: f64| w(&|s| s.job_progress(id, "fights", f, None));
            let r = wf_synergy::measure::audit(&cat, &cat, &req, &pairs, all_pairs, &progress)?;
            let mut v = wf_mcp::synergy::report_view(&r, true);
            v["assumed"] = json!(r.assumed);
            v["notes"] = json!(r.notes);
            Ok(v)
        })();
        match outcome {
            Ok(v) => w(&|s| s.job_finished(id, JobStatus::Done, Some(&v), None)),
            Err(e) => {
                let status = if cancel.load(Ordering::Relaxed) { JobStatus::Cancelled } else { JobStatus::Failed };
                w(&|s| s.job_finished(id, status, None, Some(&e)));
            }
        }
        if let Ok(mut m) = st.cancels.lock() {
            m.remove(&id);
        }
    });
    d.mark(Ok(json!({"job": id, "status": "running", "poll": "job_status, then job_result"})))
}

fn replay(state: Arc<State>, run_id: i64) -> Out {
    let store = tools::open(&state.db)?;
    let run = state.writer.lock().map_err(|e| e.to_string())?.run(run_id).map_err(|e| e.to_string())?;
    let run = run.ok_or_else(|| format!("no run {run_id}"))?;
    let now_dv = store.latest_data_version().ok().flatten().map(|d| d.id);
    let data_changed = run.data_version != now_dv;
    match run.kind.as_str() {
        "evaluate" => {
            let i = &run.input;
            let args = SimArgs {
                build: i["build"].clone(),
                scenario: i["scenario"].clone(),
                realism: (!i["realism"].is_null()).then(|| i["realism"].clone()),
                runs: i["runs"].as_u64().unwrap_or(200) as u32,
                seed: run.seed.unwrap_or(1),
                trace: 0.0,
            };
            let (_, sc, r) = tools::run_sim(&store, &args)?;
            let now = tools::compact_report(&r, &sc)["headline"].clone();
            let same = close(&now, &run.summary);
            // Rules whose status or reading changed since the run.
            let changed: Vec<Value> = store
                .rule_overrides()
                .map_err(|e| e.to_string())?
                .into_iter()
                .filter(|(_, _, at)| at.as_str() >= run.created_at.as_str())
                .map(|(id, v, at)| json!({"rule": id, "now": v, "since": at}))
                .collect();
            Ok(json!({
                "rules_changed_since": changed,
                "run": run_id, "matches": same, "then": run.summary, "now": now,
                "data_version_then": run.data_version, "data_version_now": now_dv, "data_changed": data_changed,
                "engine_then": run.engine, "engine_now": tools::ENGINE,
                "explain": if same { "same result" } else if data_changed { "game data changed since" }
                           else { "engine or rules changed since" },
            }))
        }
        "optimize" => {
            let started = start_optimize(state.clone(), run.input.clone())?;
            Ok(json!({"run": run_id, "then": run.summary, "replay_job": started["job"],
                      "data_changed": data_changed, "poll": "job_status, then job_result"}))
        }
        k => Err(format!("cannot replay a {k} run")),
    }
}

/// Equal up to float rounding (parallel sums can differ in the last bits).
fn close(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0)
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| close(v, w)))
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(v, w)| close(v, w)),
        _ => a == b,
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut db = std::env::var("WFSIM_DB").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("data/wfsim.db"));
    while let Some(a) = args.next() {
        match a.as_str() {
            "--db" => db = PathBuf::from(args.next().ok_or_else(|| anyhow::anyhow!("--db needs a path"))?),
            "-h" | "--help" => {
                eprintln!("thicc-mcp [--db PATH]   MCP server over stdio (default db: data/wfsim.db or $WFSIM_DB)");
                return Ok(());
            }
            x => anyhow::bail!("unknown argument {x:?}"),
        }
    }
    let writer = Store::open(&db)?;
    let n = wf_calib::load_overrides(&writer)?;
    if n > 0 {
        eprintln!("thicc-mcp: {n} rule override(s) from tests and patch notes in effect");
    }
    let stale = writer.interrupt_stale_jobs()?;
    if stale > 0 {
        eprintln!("thicc-mcp: marked {stale} unfinished job(s) as interrupted");
    }
    let state = Arc::new(State { db, writer: Mutex::new(writer), cancels: Mutex::new(HashMap::new()) });
    let service = Server::new(state).serve(rmcp::transport::stdio()).await?;
    service.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_compares_up_to_rounding() {
        let a = json!({"median": 17.582755334739723, "p10": 14.98815546486334});
        let b = json!({"median": 17.582755334739723, "p10": 14.988155464863341});
        assert!(close(&a, &b));
        assert!(!close(&a, &json!({"median": 17.6, "p10": 14.98815546486334})));
    }

    #[test]
    fn compact_output_drops_sources_nulls_and_digits() {
        let v = json!({"magazine": {"value": 60.0, "source": "wiki"}, "extra": {"x": 1}, "n": null, "x": 1234.56789});
        let t = tools::tidy(tools::unsource(v));
        assert_eq!(t, json!({"magazine": 60.0, "x": 1234.6}));
    }
}
