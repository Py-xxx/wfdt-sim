# Dummy Thicc

*How thicc is it, really? (Sourced.)*

A local Warframe build simulator on real game data (Public Export + wiki), with
an MCP server whose main user is Claude. The repository is MaximumPenetration;
the app, `thicc` (CLI) and `thicc-mcp` (MCP server) are Dummy Thicc. Guessed
rules show up in reports as "ass-umed": every number either has a source or says so.

## Use

Installing on Windows and a full walkthrough of the app, Claude tools and Simulacrum
tests: see [GUIDE.md](GUIDE.md). Notes for Claude and other coding agents (working rules,
code map, where the project stands): [AGENTS.md](AGENTS.md).

```bash
cargo build --release
./target/release/thicc sync          # import game data into data/wfsim.db
./target/release/thicc sim build.json --scenario scenario.json
./target/release/thicc optimize request.json
```

MCP server (stdio), for example in a project `.mcp.json`:

```json
{ "mcpServers": { "dummy-thicc": {
    "command": "/path/to/MaximumPenetration/target/release/thicc-mcp",
    "args": ["--db", "/path/to/MaximumPenetration/data/wfsim.db"] } } }
```

Tools: `search_items`, `get_item`, `search_mods`, `get_mechanic`, `list_mechanics`,
`compute_hit`, `evaluate_build`, `simulate_trace`, `compare_builds`, `explain_build`,
`optimize` (a job: `job_status`, `job_result`, `cancel_job`), `replay`, `data_status`,
`query_data`, `save_build`, `list_builds`, `manage_build` (delete, rename, favourite), and for calibration `sensitivity`, `plan_test`,
`record_test`, `measured_values`, `list_tests`, `get_test`, `stale_results`, `watch_patches`, `reset_rule`, and for
Warframes `get_ability`, `frame_stats`, `draft_script`, `validate_script`, `promote_script`,
`list_scripts`, and `companion_stats`.
Every result carries the data version, a confidence level and the assumed rules it
depends on.

## Warframes and abilities

`thicc sync` also reads every Warframe ability's wiki article: energy cost and drain, each
value per rank with the stat that scales it, and Helminth values where the article states
them. A build can carry its Warframe; its mods set Ability Strength, Duration, Range and
Efficiency, and its casts run through ability scripts:

```json
"frame": {"warframe": "Mesa Prime",
          "mods": ["Umbral Intensify", "Intensify", "Transient Fortitude", "Primed Flow", "Streamline"],
          "shards": ["+10% Ability Strength"],
          "helminth": {"replaces": "Shatter Shield", "ability": "Nourish"},
          "casts": ["Nourish", {"ability": "Peacemaker", "mode": "channel"}]}
```

Abilities can also act on enemies: marks (Molecular Prime's vulnerability, slow and death
explosions, re-primed when a new wave walks in; Breach Surge's sparks, Crystallize's growths that crit at 300%), one-time
strikes (Fractured Blast), pulses (Shock Mote, Null Star) and Prismatic Gem's beams. Pick a
form with `variant` (`{"ability": "Reservoirs", "variant": "Shock"}`); cast instant
abilities with `"mode": "once"`.

Scripted Warframes: Nova, Mesa, Titania, Citrine, Wisp, Rhino (Roar, Iron Skin, Rhino
Stomp), Saryn, Chroma, Mirage, Khora, Ember, Volt, Harrow, Revenant, Nekros (Terrify, Soul
Punch), Mag (Magnetize, Polarize), Gauss (Redline, Thermal Sunder, Kinetic Plating), Wukong
(Celestial Twin, Defy, Primal Fury) and Kullervo (Wrathful Advance, Collective Curse), plus
Gloom (Sevagoth) and Pillage (Hildryn) for the Helminth: 56 abilities in all. Some
abilities follow the fight as it goes:
- Spores spreads from dying hosts and decays with none left; Toxic Lash hits burst it,
  and Miasma deals ×4 on spored enemies.
- Hall of Mirrors holograms repeat each weapon hit at their share.
- Vex Armor's Fury and Scorn grow with damage taken and kills; Covenant gathers the
  damage it stops into flat crit chance (×4 on weak points).
- Each Whipclaw attack is a cast with a ×1–×12 combo.
- Prism ramps +25% per hit; Fire Blast strips armor; Mesmer Skin charges stop hits.
- Magnetize holds the player's target at 2x vulnerability; its field stores 25% of the
  bullet damage that hits enemies inside and deals the stored total each second, and
  explodes if the target died.
- Collective Curse shares the player's weapon and ability damage on one cursed enemy with
  every other one in its cone (50%, x Strength, at most 100%), past their armor.
- Terrify panics up to 20 enemies, nearest first: no attacks and 60% less armor while it
  lasts. Celestial Twin repeats the player's hits at 0.5x for the share of time a summon
  attacks.
- Gauss's abilities scale with his battery: the build's `"battery": 0.6` in `frame` sets
  it (default 0.75, rule `realism.gauss_battery`).

Each simplification is an `Assumed` rule (for example `ability.magnetize_store`: the field
never drains its stored damage), so reports list it.

`thicc scripts --check` validates every built-in script against the stored ability data.

The simulator spends energy on casts, keeps buffs up (`keep_up`), and drops a channel
(Peacemaker, Razorwing) when energy runs out. Killed enemies drop orbs as the wiki's drop
table says: an energy orb (25 energy) about one kill in nine, and an Eximus drops an energy orb
plus two health orbs (50 health each). The player picks up a share of them a few seconds later
(realism `orb_pickup` and `orb_delay`; good: 70% after 3 s). Equilibrium, Arcane Energize and
Health Conversion act on each pickup, and the Warframe search tries them. Simulacrum test
plans turn orbs off (scenario `"orbs": false`). Other energy (Zenurik, a squad) is the
realism setting `energy_per_s`. Abilities are short Rhai scripts (`crates/wf-script/scripts/`); scripts
written through the MCP server are validated before they can be promoted.

```bash
./target/release/thicc ability "Mesa Prime"     # a frame's four abilities, or one by name
./target/release/thicc frame build.json         # stats with sources, what each cast does
./target/release/thicc scripts --api            # the script API
./target/release/thicc script-draft Eclipse eclipse.rhai && ./target/release/thicc script-promote 1
```

## Survival

When a build has a Warframe, enemies shoot back (`"enemies_attack": false` turns it off).
Each enemy fires its wiki attack, scaled by level and faction, at its weapon's fire rate,
magazine and reload. Hits go through Overguard, overshields, shields (half damage; Toxin
skips them), the shield gate and armored health in game order, and ability reductions
(Null Star, Preserving Shell, Shatter Shield, Iron Skin) multiply in. Blinding or holding
abilities stop attacks; slows stretch them. Reports add survival chance, time to death,
damage taken and shield gates, and the optimizer ranks first the builds that survive 95%
of runs (`min_survival`, `null` turns it off). How much enemy fire lands is a realism
setting (`incoming_hit_rate`, `enemy_fire_share`) until measured.

```bash
./target/release/thicc survival build.json --enemy "Heavy Gunner" --level 200   # EHP, gate, hits to go down
./target/release/thicc incoming-test build.json --enemy Lancer --level 100       # Simulacrum plan for incoming damage
```

## Companions and loadouts

`thicc sync --wiki` imports companions (`Module:Companions/data`, checked against the
export's sentinels): body stats, kind and claws. A build can bring one, and carry its
other weapons:

```json
{"weapon": "Braton Prime", "mods": ["Serration", "Point Strike"],
 "companion": {"name": "Adarza Kavat", "mods": ["Maul", "Bite", "Hunter Synergy"],
               "precepts": ["Cat's Eye", "Sharpened Claws"]},
 "loadout": {"secondary": {"weapon": "Lex Prime", "mods": ["Hornet Strike"]}}}
```

The companion fights on its own (claws for beasts; robotic ones need `"weapon"`; a
sentinel's weapon attacks only with Assault Mode or its own attack precept, within 30 m).
Its procs land on enemies. Hunter Synergy reads the primary (the fired one, or the
loadout's). A beast or hound runs to each new target (0.5 s to pick it, then 10 m/s) before
it attacks.

Precepts the fight runs: Sharpened Claws, Cat's Eye, Charm (the 200% critical chance floor
and Reinforced Shields outcomes), Mischief (a decoy that draws fire), Pounce, Draining
Bite, Fear Sense, Viral Quills, Vicious Bond, Trample, Proboscis, Acidic Spittle, Arc Coil,
Vaporize, Medi-Ray, Protect, the hound audits and prospectuses (Equilibrium and Repo Audit,
Diversified Denial's specters, Aerial, Synergized and Focused Prospectus), and Assault Mode
style weapon precepts. Each report note says which precepts are partly simulated (and what
is left out), have no effect in a fight, or are not simulated (and why).

Enemies shoot the companion some of the time (20%, Assumed; a Mischief decoy takes half of
the attacks while it stands). Its body comes from the data plus Link, stat and recovery
mods (a hound's from `"core"` and `"bracket"`, Raiju by default); at 0 health it is down
for 60 s (Primed Regen and Regen shorten it), stops attacking, and comes back with 5 s of
invulnerability. Reports have a `companion` section: `attacks`, `attacks_per_10s`,
`damage` (precepts included), `precept_damage`, `share`, `kills`, `procs`, `retargets`,
`hits_taken`, `damage_taken`, `downs`, `time_downed`, `downed_share`, `decoy_hits`,
`attacks_stopped` and per-precept damage in `precepts`.

In a simulation the loadout fights too. `"rotation"` says which weapon to hold: the first
step whose conditions hold, e.g. `[{"weapon": "melee", "within": 6}, {"weapon":
"secondary", "loaded": true}, {"weapon": "main"}]`; without one the player uses melee
when an enemy is within 10 m and `"weapon"` otherwise. Swapping between guns takes 0.3 s
(Holster), to or from melee is instant, and each weapon keeps its own magazine. The melee
combo counts hits, with its timer from the weapon (5 s or its own) plus Combo Duration
from every weapon, an arch-gun in `"loadout": {"archgun": ...}` included (Primary and
Secondary Dexterity give +7.5 s each). "On Melee Kill" arcanes on guns gain stacks from
melee kills and lose one stack at a time; "+45% Fire Rate for Secondary Weapons" on the
melee reaches the secondary. Reports show damage, kills, shots and time held per weapon,
swaps, and the combo's peak and average multiplier (the app's Results screen has a
Loadout section for them).

A melee light attack sweeps: every enemy within Range + Sweep Radius in an arc in front
of the player is hit, the n-th one taking Follow Through^(n-1) of the damage (wiki
Melee). Range mods such as Primed Reach add metres. The arc is a realism setting,
`melee_arc` (180° by default, Assumed until a Simulacrum count settles it), e.g.
`--player '{"preset": "good", "melee_arc": 360}'`. Slams and other AoE attacks don't
use Follow Through. Reports give enemies per swing.

Heavy attacks: give a melee build (or the loadout's melee) `"heavy_at": N` and it heavy
attacks whenever the combo count is at least N (`0`: every attack, for Initial Combo
builds). A heavy attack deals the export's heavy damage times the combo multiplier,
lands after its wind-up (Wind Up Speed shortens it, attack speed doesn't), spends the
combo (Heavy Attack Efficiency keeps a share, up to 90%) and adds none. Initial Combo
(Corrupt Charge) is a floor that regrows at 40 a second. Weapon types whose heavy attack
bleeds (Nikana, Scythe, ...) force Slash, True Steel's crit counts twice, and "on Heavy
Attack" lines such as Killing Blow's count only for heavy attacks. Melee Attack Speed mods
(Fury) now speed up swings. Reports show heavy attacks, their combo multiplier and their
share of the damage.

A loadout search tries the best
weapon builds with each companion and Warframe, and also without the companion:

```sh
./target/release/thicc loadout request.json   # an optimize request plus "companions", "frames", "beam"
```

Add `"companion_search": {}` to also search each companion's mods and weapon mods: one mod
at a time, keeping the one that improves the simulated loadout most, within a budget of 80
simulations of 20 runs (`budget`, `runs`, `precept_slots`, `weapon_slots`, and `precepts` /
`weapon_mods` to search only one side). Only mods the fight acts on are candidates, and the
mods stay within capacity (`capacity`, default 60; `max_forma`).

Add `"frame_search": {}` to search the first Warframe setup on the best weapon build (the
frame needs its `casts`; its given mods stay):
1. **Helminth**: every scripted subsumable ability in each slot worth trying (the cast
   abilities, one uncast slot, and the 4th slot, where Precision Intensify counts).
2. **Aura**: the best-scoring aura goes in first, since it adds capacity (twice its drain in
   a matching slot, 80% in another).
3. **Mods, arcanes and Archon Shards**: added one at a time, or as a pair when no single one
   helps. Mods stay within 60 + aura capacity in 8 slots plus Exilus, with Forma as needed.
4. **Swap pass**: each added mod is tried against the runners-up.
5. **Helminth again**: the best five Helminth choices are tried with the final mods.

Only mods and arcanes that change the frame's resolved stats are tried, with no augments.
Shards are Tauforged unless `"tauforged": false`. Options: `budget` (500 candidate builds),
`runs` (20), `helminth.keep`, `exclude`, `capacity`, `max_forma`, and `mods` / `shards` /
`arcanes` / `helminth.enabled` to switch parts off. The result lists what was added in
order, how the Helminth choices ranked and the subsumable abilities that have no script.

Add `"levels": [100, 200, 300]` to fight every candidate (in the frame search and in the
final ranking) at each level. A build that falls short of `min_survival` (0.95 by default
with levels) at any level ranks lower. Otherwise the geometric mean of the objective across
levels decides (`opt.levels`). Each ranked loadout lists its value and survival per level.

## Synergies

Every part of a loadout gets tags for what it produces and what it uses. The
tags come from the data: mod and arcane conditions ("On Primary Weapon Kill"
uses `kill:primary`), weapon status odds (`proc:slash`), what an ability script
does (`slow`, `vulnerability`, `proc:heat`), and precepts. A few links come from
wiki articles, each with a revision id (Prismatic Gem reacts to companion
attacks; Condition Overload counts procs from any source). A link exists where
one part produces what another uses. Only measured fights say what a link is
worth.

```sh
./target/release/thicc audit build.json --scenario room.json --tags-only   # tags and links, no fights
./target/release/thicc audit build.json --scenario room.json --runs 100    # each part's worth, linked pairs
./target/release/thicc audit build.json --scenario room.json --pair "cast: Prismatic Gem" "companion: Dorma Hound"
```

A pair is measured from four fights on the same seeds: with both parts, A only,
B only, and neither. Synergy = g(both)·g(neither)/(g(A)·g(B)) − 1, where g is
how good the result is. A positive value means the two are worth more together.
A negative one is an anti-synergy: they overlap, or one gets in the other's way.
The runs are split into 5 batches; the noise is two standard errors, and values
inside it are reported as not distinguishable. Links the engine can't simulate
(enemy pulls, movement speed) are listed as "not measurable yet", not measured.

The MCP tools:
- `find_synergies`: graph only, fast. Give it an item, a mechanic or a build.
- `explain_synergy`: the four fights for one pair.
- `audit_loadout`: a job that measures every linked pair and flags
  anti-synergies and parts worth nothing.

Companion weapon attacks fire their own Prismatic Gem beam (one per ally, wiki).
A hound with no `"weapon"` fights with its model's weapon: Bhaira the Lacerten,
Dorma the Batoten, Hec the Akaten.

## Desktop app

A Tauri 2 app (React, shadcn/ui) in `app/` shows what Claude runs: it reads the same
SQLite file as the MCP server. **Jobs** follows optimizer searches live and lists the
ranked builds; **Builds** lays a build out as a mod board (cards with the mod's art,
rarity frame, drain in its slot, rank and the text at that rank; capacity and Forma as
the optimizer fits them), with one hit, the Warframe's stats, casts and EHP, the
companion's board and stats, the carried weapons, its synergies (the links its tags
make and the latest audit Claude ran on it), a JSON editor, rename, delete, a favourite star,
and **New build**, which turns menu choices into a ready prompt for any Claude Code session
(favourites are listed first), and side-by-side
comparison; **Results** replays a stored fight from its seed
with distributions, DPS over time, uptimes, energy and ammo, and survival. ⌘K searches
builds, mods, weapons, Warframes, enemies, companions and rules, with a preview of each.
**Mechanics** lists every rule with its status, wiki source (with revision), why it
is assumed, the readings a test can tell apart, its tests and the runs that used it.
**Tests** shows Simulacrum recipes and predictions and records what you saw; the
engine judges the result and updates the rule. **Data** shows the data version, each
source file and wiki page, patch notes read, out-of-date results and where the Public
Export and the wiki disagree. **Settings** sets how you play (realism), the survival
target and named scenarios. The MCP tools use these settings when a request leaves
them out and list what they took under `from_settings`; a scenario can be given by
its saved name.

Pictures come from the wiki: its data modules name each item's file (`Icon` / `Image`),
the app downloads it once into `data/art/` and serves it from disk after that.

```bash
cd app && npm install
npx tauri dev                          # dev window with hot reload
npx tauri build --bundles app          # "Dummy Thicc.app" in target/release/bundle/macos
```

The app finds the database through `WFSIM_DB`, then `data/wfsim.db` above the working
folder, then the repository's copy.

## Calibration

Rules are wiki-stated, assumed, measured or contradicted. Assumed rules with another
plausible reading have alternatives the engine can run (`thicc rules --status testable`).

```bash
./target/release/thicc sensitivity build.json --scenario scenario.json   # what each alternative changes
./target/release/thicc plan-test --rule dot.first_tick                    # Simulacrum recipe + predictions
./target/release/thicc record-test 1 '[{"key": "dot.Slash.ticks", "value": 6}]'
# a fight test: any 10-90% spread in a sim report is a fight.<path> key
./target/release/thicc plan-test --rule enemy.melee_timing --build build.json --scenario butchers.json \
    --observe fight.survival.hits_taken,fight.survival.enemy_attacks --player good
./target/release/thicc measure melee_arc 140 --note "Nikana Prime, 10 swings, patch 39.1"  # a measured realism value
./target/release/thicc stale                                              # runs to replay
./target/release/thicc patches                                            # flag rules new patch notes touch
```

A test whose observations fit one reading alone marks the rule measured (adopting the
alternative as the engine's default if that is what fit); fitting none marks it
contradicted. A rule with no alternative can still be tested: name what to read with
`--observe` (keys or prefixes) and the test checks the engine's own prediction; a fit
marks it measured, a mismatch contradicted. Fight readings (hits taken, enemies per
swing, companion attacks, anything the report has as a spread) are judged against the
simulated 10-90% range, widened by 10%.

Realism fields that are really game behaviour (`melee_arc`, `incoming_hit_rate`, ...)
can be stored as measured values with `thicc measure` or the `measured_values` tool;
every fight then uses them unless the request sets the field itself.
`thicc sync` reads new patch notes after importing a new game version.

## Crates

- `wf-core`: data types. `wf-store`: SQLite. `wf-import`: Public Export + wiki import.
- `wf-engine`: hit calculator and the mechanics rules registry (every rule sourced to a wiki revision or marked assumed).
- `wf-sim`: event-by-event combat simulator. `wf-opt`: build optimizer.
- `wf-synergy`: produce/use tags, the link graph, and pair measurements from matched fights.
- `wf-calib`: sensitivity, Simulacrum test plans, verdicts, stale results, patch watcher.
- `wf-script`: ability scripts (sandboxed Rhai), built-in scripts, validation.
- `wf-cli` (`thicc`) and `wf-mcp` (`thicc-mcp`; also a library the app calls). `app/src-tauri` (`dummythicc-app`): the desktop app.
