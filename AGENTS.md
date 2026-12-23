# AGENTS.md: working on Dummy Thicc (for Claude and other coding agents)

Read this first in every session. It replaces the local `CLAUDE.md`, `HANDOFF.md` and
`docs/SPEC.md` on machines that don't have them. To make Claude Code load it automatically,
put a one-line `CLAUDE.md` (gitignored) in the repo root:

```
@AGENTS.md
```

User-facing install and use instructions are in [GUIDE.md](GUIDE.md); the feature reference
is [README.md](README.md).

## What this is

A local Warframe build simulator, built with Claude as its main user. It finds the
strongest build you can actually reach in a mission, using real game data and an
event-by-event simulator, not mental math or theoretical peaks.

- Rust engine, an MCP server `thicc-mcp` (41 tools), a CLI `thicc`, and a Tauri 2 desktop
  app "Dummy Thicc". All read one SQLite file, `data/wfsim.db`.
- The repository is MaximumPenetration (GitHub: Py-xxx/wfdt-sim). Keep the old internal
  names: the `wf-*` crate names, `data/wfsim.db`, the `WFSIM_DB` variable and the bundle id
  `dev.wfsim.app`.

### Principles (from the spec)

1. **Real over theoretical.** Time is simulated: fire rate, reload, ammo, ramp-ups, cast
   times, buff uptime, retargeting, enemy movement. Builds are ranked on sustained numbers.
2. **Every mechanic has a source and a status.** It is measured in the Simulacrum, stated by
   the wiki, or assumed, and every result lists the assumed rules it depends on.
3. **Data is pulled, never typed in.** Stats, mods and compatibility come from the game's
   Public Export and the wiki, refreshed after every update.
4. **Calibrated against the game.** Predictions are checked against Simulacrum measurements.
5. **Survival counts.** A build that dies at the target level ranks below one that survives.
6. **Explainable.** Results show stat breakdowns, what each part is worth, assumptions, and
   what to test next.
7. **Any mod by default.** No owned-inventory filter (maybe later).

## How to work with this user (follow these)

- **The user commits and pushes.** Never commit or push unless the user says so for that
  work. When work is ready, give a ready one-line command:
  `git commit -m "..."` (the message says what the change does).
- **Propose before each milestone.** Lay out the scope, data types and open questions with
  a recommendation, and wait for an OK ("Approved, build it") before writing code.
- **Real data over theory.** Numbers come from the Public Export, the wiki (always with the
  page revision `oldid`), or Simulacrum measurements. Anything guessed is an `Assumed` rule
  with a note, and results say so. The old Python sims (not in this repo) were reference
  only: never copy how they did things.
- **Use the wiki for enemy attacks** and other mechanics the export lacks.
- **Realistic, not peak.** Defaults model real play (the `good` preset). Simplify only if
  results stay reliable.
- **Gitignored, keep it that way:** `/docs`, `/data`, `CLAUDE.md`, `HANDOFF.md`, `.claude/`
  and `.mcp.json`. This file is the tracked exception: it is how a new machine learns the
  project.
- **Disk space is tight.** Check free space before big builds. Use one shared `target/`.
  Don't create git worktrees or parallel worktree sessions without asking. Keep scratch
  database copies few, and delete them when done.
- **Keep the "Where it stands" section below current.** Update it at the end of every task
  and before stopping, and include it in the work's commit. If the user must stop
  suddenly, stop at once, say what is done and what is not verified, and give a commit
  message for what exists.

## Building and checking

```bash
cargo build --release                       # thicc, thicc-mcp
cargo fmt --all
cargo clippy --workspace --all-targets      # 2 old warnings in wf-import (merge/mod.rs, sync.rs) are expected
cargo test --workspace                      # about 300 tests
cd app && npx tsc --noEmit                  # app type check
cd app/src-tauri && cargo clippy --all-targets
```

Run all of these before handing work over. On Windows the user builds and installs with
`build.cmd` (`scripts/build.mjs`): optional pull, npm ci, thicc + thicc-mcp, a first-run
`sync --wiki`, the NSIS installer (the old one deleted first), then optional install and start.
Keep it working when the build changes. `rustfmt.toml` sets max_width 120.
- macOS has no `timeout`; wrap anything that might hang as
  `perl -e 'alarm 300; exec @ARGV' cargo test ...`.
- Windows: build with the MSVC toolchain. Close the app and `thicc-mcp` before rebuilding,
  since Windows won't overwrite a running `.exe`.

## Data

- `thicc sync --wiki` builds or refreshes `data/wfsim.db` from the Public Export and the
  wiki's Lua data modules and articles (abilities, enemies, companions, patch notes).
  `thicc status` shows the data version and counts.
- **Back up the database before anything that writes to it** (a copy is enough with the
  app closed, or `sqlite3 data/wfsim.db ".backup <copy>"`). For trial runs, point
  `WFSIM_DB` at a scratch copy so test plans and runs from experiments don't pile up in
  the real one.
- New wiki data gets a trimmed real fixture in `crates/wf-import/tests/fixtures/`.

## Code map

| Crate | Role |
|---|---|
| `wf-core` | Types (weapons, mods, frames, enemies, companions, Sourced values) |
| `wf-store` | SQLite store |
| `wf-import` | Public Export + wiki import (`thicc sync [--wiki]`) |
| `wf-engine` | Hit calculator, **rules registry** (`src/rules.rs`), frames, defences, precepts |
| `wf-sim` | Event-driven fight (`src/fight.rs` + `fight/` for enemy AI, movement, companions, survival, powers, fields), Monte Carlo reports (`report.rs`) |
| `wf-opt` | Optimizer: capacity and Forma (`capacity.rs`), loadout search, companion mod search (`pet.rs`) |
| `wf-calib` | Calibration: test plans, verdicts, `fight.*` readings, sensitivity, measured values |
| `wf-script` | Rhai ability scripts; built-ins in `crates/wf-script/scripts/` (54) |
| `wf-synergy` | Produce/use tags, link graph, pair measurements from matched fights |
| `wf-mcp` | `thicc-mcp` (rmcp, stdio), also a library the app calls |
| `wf-cli` | `thicc` |
| `app/` | Tauri 2 + React/TypeScript + Tailwind + shadcn/ui + Recharts + TanStack Table |

### Rules: how mechanics are written

Every mechanic is a `rule!` in `crates/wf-engine/src/rules.rs` with:
- a **status**: `WikiStated`, `Assumed`, `Measured` or `Contradicted`;
- a **source** constant (wiki page URL with `?oldid=`), or `NONE` for assumptions;
- a **note** for Assumed rules saying what is unknown.

`alt!` adds an alternative reading that a build can switch to (`"assume"`) and a test can
pick between. Code records each rule it uses (`rules.add("id")`); reports list the assumed
ones. Simulacrum tests move rules to Measured or Contradicted.

### Tests

- Wiki worked examples: `crates/wf-engine/tests/wiki_examples.rs`.
- Simulator behaviour: `crates/wf-sim/tests/sim.rs` (synthetic weapons and enemies,
  `steady()` realism), `enemies.rs` (enemy AI and status on the player), `companions.rs`.
- Every new mechanic gets a test that names its rule id.

### App

Dark, dense, monospace tabular numbers, one accent colour, status badges for rule
statuses. The app reads the same SQLite file as the MCP server. It may record tests and
save and edit builds, but starting optimizer jobs stays with Claude for now. Screens:
Jobs, Builds, Results, Mechanics, Tests, Data, Settings.

## Where it stands (update this)

Last updated: 2026-12-23, M14 plus build management and a less lethal enemy model (not yet committed). (The detailed history of each milestone up to M13 is
kept only on the Mac, in the gitignored `docs/old-HANDOFF.md`; git log has the rest.)

| # | Milestone | State |
|---|---|---|
| 1–5 | Data layer, hit calculator, combat sim, optimizer + MCP, calibration tools | done |
| 6–7 | Warframes and ability scripts; survivability (enemies shoot back) | done |
| UI 1–2 | Tauri app: Jobs, Builds, Results, Mechanics, Tests, Data, Settings | done |
| 8a/8b | Companions and loadouts; synergies (tags, graph, matched-fight pairs) | done |
| 9, 11 | More frames: 19 scripted, 54 abilities | done |
| 10 | Loadout fights: weapon swaps, melee combo, melee sweep, heavy attacks | done |
| 12 | Realism for in-game tests: enemy AI, ability realism, companions take fire, `fight.*` test readings | done |
| 13 | Player Puncture/Cold/Radiation, companion mod capacity, heavy-attack triggers, app test presets | done |
| 14 | Warframe build search (`frame_search`: Helminth, aura, mods, arcanes, shards), ranking across `levels`, Gloom + Pillage, frame bug fixes | done |

Scripted frames: Nova, Mesa, Titania, Citrine, Wisp, Rhino, Saryn, Chroma, Mirage, Khora,
Ember, Volt, Harrow, Revenant, Nekros, Mag, Gauss, Wukong, Kullervo, plus Gloom and Pillage for
the Helminth (56 abilities). **Adding frames is paused** by the user's choice.

M14 in short:
- `optimize_loadout` takes `frame_search` (`crates/wf-opt/src/frame_search.rs`) and `levels`.
- Frame search steps: Helminth (scripted subsumables in the slots that matter), aura first,
  greedy mods/arcanes/shards with pairs when single steps stall, a swap pass, then the top 5
  Helminth choices again.
- Scoring: a survival gate at every level (`min_survival`, default 0.95), then the geometric
  mean (`opt.levels`).
- Real-data check (Nova, Steel Path, levels 100/200/300, Braton Prime fixed): the search found
  72.3 s geometric mean with ≥98% survival, beating the hand-made "Nova scaling" frame
  (73.8 s). Both hinge on Ensnare's `ability.disarm` (Assumed).

2026-12-23 changes:
- New build (Builds screen): menus for build type, frame, casts, weapons, companion, focus,
  faction, levels, mission, energy, survival, Forma and notes become a prompt for any Claude
  Code session (`app/src/lib/buildPrompt.ts`, `app/src/components/newBuild.tsx`). It names the
  project folder (from the database path), AGENTS.md, the MCP tools and the rules. Nothing runs
  in the app; answers are kept in localStorage.
- Saved builds can be deleted, renamed and favourited (schema v8 `favorite` column; MCP
  `manage_build`; star, Rename and Delete in the app's Builds screen; favourites list first).
- Null Star was cast once and never again (its particle pulse kept the cast "on"). Kept-up
  casts with charges are now recast at half (`frame.recast_charges`, Assumed), refilling
  them. Through the Helminth its cap is 75% (wiki).
- Frame search: survival differences under two deaths' worth of runs are noise.
- Molecular Prime: its slow already covered movement and attacks; it now re-primes when a new
  wave walks in (`ability.recast_wave`, Assumed: at least half the enemies in reach
  unprimed). Cold procs now slow enemies (50%, +5% a stack, 90% at nine; `status.cold_slow`),
  and slows stack. In the Nova check Pillage still beats Molecular Prime: both use the whole
  ~800 energy a fight, and Pillage's armor strip is worth more per energy at Steel Path.
- Health and energy orbs from kills (`crates/wf-sim/src/fight/orbs.rs`; scenario `orbs`,
  realism `orb_pickup`/`orb_delay`), with Equilibrium, Arcane Energize and Health Conversion
  read from their text (`FrameStats.orbs`). Simulacrum plans turn orbs off. With orbs, the
  Nova search picked no health mods (Blind Rage, Transient Fortitude, Precision Intensify,
  Narrow Minded, Archon Flow, Energy Siphon, Arcane Energize, Helminth Pillage).
- Nova re-check (Braton Prime, levels 100/200/300): the search now picks Blind Rage, Archon
  Intensify, Power Drift, Augur Secrets, Fleeting Expertise and strength shards, with only
  Adaptation and Regenerating Vitality for survival; Helminth Terrify for Molecular Prime
  (Terrify's fear counts as a disarm, Assumed).

### Next

The agreed list (2026-12-23), in order:

1. **In-game tests** (the user, on the Windows PC). Plan from the app's Tests screen or with
   `plan_test`, record with `record_test`, store single numbers with `measured_values`; 5 tries,
   medians. A test plans a fight with `scenario` + `observe` (`fight.<path>` keys, any spread in
   a sim report) + `realism`, judged against the 10–90% range widened by 10%. Order:
   1. Lancer fire (`enemy.burst_fire`, `enemy.aim_graph`): the 0.1 aim scale is a guess and
      every survival number depends on it.
   2. Ensnare on Elite Lancers (`ability.disarm`, also Terrify): Nova's Helminth picks lean on it.
   3. Heavy Gunner, Butcher (`enemy.melee_timing`, `enemy.melee_hits`, `enemy.ai_movement`),
      melee arc (`melee_arc`), companion attack rate and aggro (`companion.attack_rate`,
      `companion.aggro`, `companion.decoy_aggro`).
   4. Molecular Prime on Lancers: do primed enemies fire 50–75% slower (`ability.slow`)?
   When a test contradicts a rule, fix the model, cite the measurement (status Measured) and
   re-run stale results (`stale_results`).
2. **Claude's options meanwhile** (the user picks):
   a. Nova search with the user's weapons (Exergis, Furis Incarnon).
   b. Energy realism per mission (Zenurik, squad energy, Vacuum): Nova uses up ~800 energy a
      fight, which decides Pillage over Molecular Prime.
   c. Look through the app screens on the Windows build together.
3. **Bugs and model gaps:** energy too tight (above); 10 Cold stacks are a 95% slow, not a 3 s
   freeze; shield recharge mods and arcanes aren't read; enemies all aggro at once with line of
   sight, no Eximus auras, no Acolytes; no Blast, Bind or faction procs on the player; no
   finishers or mercy kills; Titania's size and Razorflies aggro.
4. **Frame search gaps:** the weapon stays fixed during it; no augments; conditional mods the
   fight reads are never candidates; greedy (pairs and a swap pass help); 46 subsumables
   unscripted (Silence, Antimatter Drop among them).
5. **Unverified app work:** M12–M14 screens with real data; Builds star/rename/delete; the Jobs
   Warframe search section with a real job; the Butcher, melee arc, companion aggro and ability
   presets in `app/src/lib/presets.ts` against a real database; the New Build prompt dialog.
6. **Later:** adding frames (paused); `companion_search` with real data; Exalted weapons in the
   synergy universe; Simulacrum checks for Covenant absorbed totals, holograms with Galvanized
   stacks, Spores spread counts.

### Open items and known simplifications

- Fixed in M14 (found while building "Nova scaling"): flat shard values, Energy Siphon
  (+0.6/s to the squad) and Energy Nexus regen, Precision Intensify on the 4th slot only,
  Adaptation and Catalyzing Shields in fights, Condemn as a forward wave, and Ensnare and
  Condemn recast on enemies they don't hold. The saved "Nova scaling" build still has its old
  custom Energy Siphon line and percentage shards: replace them with the real mod and flat
  shards.
- Frame search limits: no augments; only mods that change resolved frame stats are tried
  (conditional mods the fight reads are not); greedy (pairs and one swap pass help); 46
  subsumable abilities have no script and are listed as not compared.
- Slows: the strongest ability slow and Cold's slow multiply (`ability.slow_stack`, Assumed;
  the wiki only says they stack). Ten Cold stacks freeze, which is held to a 95% slow rather
  than stopping the enemy for 3 s.
- Enemy aim curves are invented (the wiki's Accuracy page has only images and no hit rate).
  Since 2026-12-23 they are scaled by 0.1 (`AIM_SCALE`; a Lancer at 15 m lands about 5% of
  shots on a good player), following the user's play: most enemy shots miss. The old
  full-size curves are the `high` reading of `enemy.aim_graph`. `enemy.*` fire rules are
  Assumed until the Lancer fire test.
- Orbs (2026-12-23): kills drop them per the Pickups drop table. The rows for normal and
  heavy units are blank, so every non-Eximus unit uses the Sniper row: 10.85% energy, no
  health. Pickup share and delay are realism guesses (`realism.orb_pickup`). No Vacuum,
  Zenurik, Universal orbs, Synth Deconstruct or squad orbs. Regular enemies give no health
  back, so long fights with a weak weapon still wear the player down.
- Player status: Blast, Bind and faction procs aren't simulated. Puncture's size is
  ambiguous on the wiki (alt `literal`).
- No finishers or mercy kills, so those triggers link to nothing (synergy notes say so).
- No Vortex (Vauban isn't scripted).
- Titania's Razorflies (aggro) and her small size aren't modelled (`defense.evasion`).
- Synergy universe: Exalted weapons aren't in it.
- Simulacrum tests worth queuing later: Covenant absorbed totals, hologram hits with
  Galvanized stacks, Spores spread counts.

## Testing workflow details (what the in-game guide said)

- Record at 60 fps with damage numbers on; count from the recording. 5 fresh spawns per
  test, take the median. Note the game patch.
- Fight readings count over the whole fight (scenario length, or until all are dead).
  Start the stopwatch on the first shot.
- "Frozen" enemies in a recipe mean `enemy_ai: false`.
- Melee arc: Nikana Prime, no Range mods, 12 grouped Lancers at level 30 (so one swing
  doesn't kill), 10 light swings, enemies hit per swing. Or store the arc directly:
  `thicc measure melee_arc <degrees> --note "..."`.
- Companion attack rate: no precepts, one Lancer dummy, AI off, 30 s, count attacks
  (`fight.companion.attacks_per_10s`). Aggro: AI on with 4 Lancers, read
  `fight.companion.hits_taken` and `fight.companion.downs`.
- Status on the player: an enemy that procs Toxin/Slash (Scorpion, Toxic Ancient); check
  tick numbers and that Toxin skips shields.
