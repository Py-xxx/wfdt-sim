# Dummy Thicc: install and use guide (Windows)

Written for a Windows 10/11 PC. Paths below assume the repository lives in
`C:\dev\MaximumPenetration`. Change them if you put it somewhere else.

Dummy Thicc has three parts, all reading the same database file (`data\wfsim.db`):

| Part | What it is | What you use it for |
|---|---|---|
| `thicc-mcp.exe` | MCP server | Claude's tools: builds, simulations, optimizer jobs, tests. **The main way to use it.** |
| Dummy Thicc app | Desktop window (Tauri) | Look at builds, results, rules, plan and record Simulacrum tests, settings |
| `thicc.exe` | Command line | The same things by hand, and `sync` to import game data |

The simulator runs on the CPU and uses every core (a 12th gen i5 is plenty). The GPU is
not used.

---

# Part 1: Install

## 1. Install the tools (once)

Install these in order. Use the defaults unless a step says otherwise.

1. **Git for Windows**: https://git-scm.com/download/win
2. **Visual Studio 2022 Build Tools**: https://visualstudio.microsoft.com/visual-cpp-build-tools/
   In the installer, tick **"Desktop development with C++"**. It brings the MSVC compiler and
   the Windows SDK, which Rust needs on Windows. About 6 GB.
3. **Rust**: https://rustup.rs. Run `rustup-init.exe` and accept the default
   (`x86_64-pc-windows-msvc`).
4. **Node.js LTS** (22 or newer): https://nodejs.org. It's only needed to build the app.
5. **WebView2**: already on Windows 10/11. If the app window opens blank, install the
   "Evergreen Bootstrapper" from https://developer.microsoft.com/microsoft-edge/webview2/.

Open a **new** terminal (PowerShell) after installing, so the new tools are on PATH, and
check them:

```powershell
git --version; rustc --version; cargo --version; node --version; npm --version
```

## 2. Get the code

```powershell
mkdir C:\dev; cd C:\dev
git clone -c core.autocrlf=false https://github.com/Py-xxx/wfdt-sim.git MaximumPenetration
cd MaximumPenetration
```

`core.autocrlf=false` keeps the test fixtures byte-for-byte as they are on the Mac.

## 3. Build, import the data and install: `build.cmd`

Double-click **`build.cmd`** in the repo folder (or run `.\build.cmd` in a terminal). It:

1. Stops if Dummy Thicc or a Claude session using its tools is running (their `.exe`
   files are locked while they run).
2. Asks **"Pull the latest code first?"** On a fresh clone, answer `n`.
3. Installs the app's npm packages and builds `thicc.exe` and `thicc-mcp.exe`.
4. If there's no database yet, asks to **import the game data** (`thicc sync --wiki`).
   Say `y`: it needs internet and takes a few minutes.
5. Deletes the old installer and builds a new one in
   `target\release\bundle\nsis\Dummy Thicc_0.1.0_x64-setup.exe`.
6. Asks **"Install it now?"** This installs over any existing Dummy Thicc (for your user,
   in `%LOCALAPPDATA%\Dummy Thicc`, with a Start menu entry).
7. Asks **"Start it now?"**

The first run takes 10–20 minutes and about 5 GB in `target\`; later runs take a minute
or two. The installed app finds the database in this folder (`data\wfsim.db`) on its own,
so keep the repo where it is.

Check the data afterwards:

```powershell
.\target\release\thicc.exe status
```

It should show about 926 weapons, 1909 mods, 128 Warframes and 1086 enemies. (A fresh sync
on the Mac gave exactly the same counts as the database built up there.) You start with no
saved builds, tests or measured values: they build up as you use it.

<details><summary>Doing it by hand instead</summary>

```powershell
cargo build --release -p wf-cli -p wf-mcp
.\target\release\thicc.exe sync --wiki
cd app; npm ci; npx tauri build --bundles nsis; cd ..
```

`npx tauri build --no-bundle` skips the installer and leaves the app as
`target\release\dummythicc-app.exe`. `npx tauri dev` opens a development window that
reloads as the code changes.
</details>

## 4. Connect Claude (the main way to use it)

Install **Claude Code** (the desktop app's Code tab, or the CLI) on the PC. Then create
`C:\dev\MaximumPenetration\.mcp.json` (gitignored), using forward slashes:

```json
{
  "mcpServers": {
    "dummy-thicc": {
      "command": "C:/dev/MaximumPenetration/target/release/thicc-mcp.exe",
      "args": ["--db", "C:/dev/MaximumPenetration/data/wfsim.db"]
    }
  }
}
```

Then tell Claude about the project. Everything it needs (your working rules, how the code
fits together, where things stand, what's next) is in the tracked file
[AGENTS.md](AGENTS.md). Make Claude Code load it in every session with a one-line local
`CLAUDE.md`:

```powershell
Set-Content -Path C:\dev\MaximumPenetration\CLAUDE.md -Value "@AGENTS.md"
```

Open a Claude Code session in `C:\dev\MaximumPenetration` and approve the `dummy-thicc`
server when asked. Check it with: *"Run data_status on dummy-thicc, and tell me where the
project stands."*

## 5. Updating later

After you push changes (or Claude does), run **`build.cmd`** again and answer `y` to
"Pull the latest code first?". It rebuilds everything and offers to install and start the
new version. Local edits are set aside and put back during the pull, never discarded.

When a new game patch is out, import it (this also reads new patch notes and flags the
rules they touch):

```powershell
.\target\release\thicc.exe sync
```

## Troubleshooting

| Problem | Fix |
|---|---|
| `link.exe not found` / `MSVC` errors | Build Tools are missing the "Desktop development with C++" workload (step 1.2). |
| Build fails with "Access is denied" on an `.exe` | The app or `thicc-mcp` is still running; close it and any Claude session using it (Task Manager if needed). `build.cmd` checks this first. |
| App opens but shows no data | Run `thicc.exe sync --wiki` (step 3). Or it found a different database; set the path: `setx WFSIM_DB C:\dev\MaximumPenetration\data\wfsim.db`, then reopen the app. |
| App window is blank | Install WebView2 (step 1.5). |
| Claude doesn't list the tools | Check the paths in `.mcp.json` (forward slashes), that `thicc-mcp.exe` exists, then restart the session. |
| Windows SmartScreen warns about the installer | It's unsigned because you built it yourself: **More info → Run anyway**. |
| Antivirus quarantines a fresh `.exe` | Add an exclusion for `C:\dev\MaximumPenetration\target`. |
| "database is locked" | Two programs writing at once; it retries, but close any extra `thicc` commands. |

---

# Part 2: Use

## How it works, in short

Every number comes from the game's Public Export or a wiki page (with revision). Anything
the sources don't say is an **Assumed** rule, and every report lists the assumed rules its
numbers depend on. You make those rules real by testing in the Simulacrum: a test that fits
marks a rule **Measured**; one that doesn't marks it **Contradicted** so it gets fixed.

Results model **realistic play**, not theoretical maximums. You choose how well you play
with a realism preset:

| Preset | Accuracy | Headshots | Notes |
|---|---|---|---|
| `casual` | 60% | 10% | Slow retargeting, more downtime, moves 20% of the time |
| `good` (default) | 80% | 35% | Aims, moves 40% of the time; enemy AI on |
| `perfect` | 100% | 100% | Ceiling only; not what you'll see in a mission |

Set your default in the app's **Settings**. Values you measure in the Simulacrum replace
the estimates automatically.

## A. Using it through Claude (recommended)

Talk to Claude in a session opened in the repo folder. It knows the tools. Things to ask:

**Look things up**
- *"Show me Soma Prime's stats and where each number comes from."*
- *"What does Condition Overload actually do in the engine? Is it measured?"*

**Evaluate a build**
- *"Simulate Rhino with Soma Prime (Serration, Split Chamber, Point Strike, Vital Sense,
  Hammer Shot, Primed Bane of Grineer...) and a Smeeta Kavat against 6 Lancers and
  4 Butchers at level 100, good preset. Will I survive?"*
- *"Compare these two Soma builds on steel path Grineer."*
- *"Explain why build B wins."*

**Optimize**
- *"Find the best Soma Prime build against level 150 Grineer, 60 capacity, at most 2 Forma."*
- *"Search a whole loadout: Soma Prime, Rhino or Mesa, Smeeta or Dorma, and search the
  companion's mods too."* (Companion mods are kept within 60 capacity.)
- *"Find the strongest Nova build that scales: search her Helminth ability, mods and
  shards, cast Molecular Prime and Null Star, Steel Path Grineer at levels 100, 200 and
  300, with Braton Prime as the weapon."* Claude runs a frame search across those levels.
  The Jobs screen shows the build and its time and survival at each level. It also shows
  the order the search added things and how the Helminth choices compared.
- Optimizer runs are **jobs**: they show live in the app's **Jobs** screen. Claude collects
  the result when it's done.

**Synergies**
- *"Audit this loadout's synergies. Which parts are worth nothing?"*
- *"Does Prismatic Gem really work with Dorma Hound? Measure the pair."*

**Testing**
- *"Plan the Lancer fire test for my Rhino build."* then, after playing it:
  *"Test 7: 14 shots per Lancer per 10 s, 6 hits taken, 210 per hit, downed at 19 s,
  patch 39.1."*

Claude saves builds you like (*"save this as Soma steel path"*); they appear in the app.

## B. The desktop app

Left sidebar, top to bottom. **Ctrl+K** searches everything (builds, mods, weapons,
frames, enemies, companions, rules) from any screen.

- **Jobs**: optimizer searches as they run, then the ranked builds. Click one to open it.
- **Builds**: your saved builds as a mod board: cards with art, drain per slot, capacity
  and Forma; frame stats, casts and EHP; the companion's board; carried weapons; the
  synergy links and the latest audit. There's a JSON editor and side-by-side compare.
  Star a build to keep it at the top; Rename and Delete are in the build's header.
  **New build** asks what you want from menus (build type, frame, weapons, companion, how
  it should perform, faction, levels, mission, energy, survival, Forma, notes) and writes a
  prompt to paste into any Claude Code session: it says where the project and database
  are, which tools to use, and what to report back. Your last answers are remembered.
- **Results**: a stored fight replayed from its seed: damage distribution (median and
  10–90% range), DPS over time, buff uptimes, energy, ammo, survival. New sections:
  - **Incoming fire**: shots per enemy, hits per 10 s, damage per hit, time to be downed,
    status procs you took.
  - **Abilities**: damage per ability.
  - **Companion**: attacks, damage, kills, hits taken, downs, time downed.
- **Mechanics**: every rule with its status badge (Wiki stated / Assumed / Measured /
  Contradicted), wiki source and revision, why it's assumed, and which tests and runs used
  it. "Plan test" from a rule starts a test for it.
- **Tests**: plan, run and record Simulacrum tests (section C).
- **Data**: data version, sources, wiki pages read, patch notes, results that a data or rule
  change made stale, and where the export and the wiki disagree.
- **Settings**: your realism (how you play), the survival target, saved scenarios, and the
  **Measured values** panel. A field with a measured value carries a "measured" tag.

The app records tests and saves and edits builds. Starting optimizer jobs stays with
Claude.

## C. Testing in the Simulacrum (how the results get good)

The biggest uncertainty right now is enemy behaviour (how often they shoot, how much
lands), then melee arcs and companions. Each test settles one or more Assumed rules.

**Before you start**
- Record with ShadowPlay (Alt+F9 on the 3060) or OBS at 60 fps, with damage numbers on.
  You'll count from the recording, not live.
- Note the game patch (shown on the login screen).
- Bring exactly the build you plan with: same mods, ranks, arcanes, companion.

**The loop**

1. **Plan.** In **Tests**, click **Plan test** and pick a preset chip:

   | Preset | Settles | Setup |
   |---|---|---|
   | Lancer fire | `enemy.burst_fire` | 3 Lancers, level 100, AI on; stand still 10 s without shooting, then repeat while moving |
   | Heavy Gunner fire | `enemy.aim_graph` | 2 Heavy Gunners, level 100 |
   | Butcher | `enemy.melee_timing`, `enemy.melee_hits` | 4 Butchers; swings per 10 s, share that land, time to reach you |
   | Melee arc | `melee_arc` | Nikana Prime, no Range mods, 12 frozen grouped Lancers; enemies hit per swing, 10 swings |
   | Companion attack rate | `companion.attack_rate` | Your companion, no precepts, one Lancer, AI off, 30 s |
   | Companion aggro | `companion.aggro` | Companion with 4 Lancers, AI on; its hits taken and downs |
   | Ability numbers | ability scripts | Your frame's abilities on a dummy |

   Pick the saved build you'll bring (matching builds are listed first), then **Plan**. You
   get the setup, what to count, and the sim's prediction as **median (10–90%)**.
   Or ask Claude to plan it.

2. **Play it.** Do **5 fresh spawns** per test. Start the stopwatch on your first shot (or
   when enemies spawn, for fire tests). Count from the recording and take the **median of
   the 5**.

3. **Record.** Open the test in **Tests** and enter your medians, or paste them to Claude
   with the test id and patch. The engine judges it at once:
   - **Fits** the predicted range (10–90%, widened by 10%): the rule becomes **Measured**.
   - **Fits an alternative reading only**: the engine switches to that reading.
   - **Fits nothing**: the rule becomes **Contradicted**. Tell Claude so it can fix it.

   A strip shows the rule's status before and after, and how many stored results the change
   affects (Data → stale results lists them to re-run).

4. **Single numbers** (a melee arc in degrees, a hit rate) go in **Settings → Measured
   values** with a note (setup, tries, patch). Every later fight uses them.

**Order to test in:** Lancer fire → Heavy Gunner → Butcher → melee arc → companion attack
rate → companion aggro → the abilities you actually use. The first three move every
survival number.

**Status effects on you** are now in the fight: Cold slows your fire rate (−10% per stack,
4 stacks), Puncture weakens your damage (×0.7, Assumed), Radiation halves your gun hit
chance (Assumed). Worth checking against an enemy that procs them.

## D. The command line (optional)

Everything Claude does is also a command. From the repo folder in PowerShell (`thicc` is
`.\target\release\thicc.exe`). In PowerShell, put inline JSON in single quotes, or save it
to a `.json` file and pass the path (easier on Windows).

```powershell
.\target\release\thicc.exe show "Soma Prime"                       # item with sources
.\target\release\thicc.exe calc build.json --target target.json    # one hit
.\target\release\thicc.exe sim build.json --scenario room.json --player good
.\target\release\thicc.exe optimize request.json
.\target\release\thicc.exe loadout request.json
.\target\release\thicc.exe audit build.json --scenario room.json
.\target\release\thicc.exe rules --assumed                         # what's still a guess
.\target\release\thicc.exe plan-test --rule enemy.burst_fire --build rhino.json --scenario room.json --observe fight.incoming.hits_per_10s --player good
.\target\release\thicc.exe record-test 7 '[{"key": "fight.incoming.hits_per_10s", "value": 6}]'
.\target\release\thicc.exe measure melee_arc 140 --note "Nikana Prime, 10 swings, patch 39.1"
.\target\release\thicc.exe stale                                   # results to re-run
.\target\release\thicc.exe --help                                  # everything else
```

A build file (`build.json`):

```json
{
  "weapon": "Soma Prime",
  "mods": ["Serration", "Split Chamber", "Point Strike", "Vital Sense", "Hammer Shot"],
  "frame": {
    "warframe": "Rhino Prime",
    "mods": ["Intensify", "Streamline", "Vitality", "Steel Fiber"],
    "casts": ["Iron Skin", "Roar"]
  },
  "companion": { "name": "Smeeta Kavat", "mods": ["Link Vitality", "Link Fiber"], "precepts": ["Charm"] },
  "loadout": { "melee": { "weapon": "Nikana Prime", "mods": ["Pressure Point"] } }
}
```

With a melee in the loadout, the player swings when an enemy is within 10 m and shoots
otherwise. Add `"rotation"` to change that (see README → Companions and loadouts), or
leave the melee out to test the gun alone.

A scenario file (`room.json`). Scenario kinds are `single_target`, `room` and `dummy`:

```json
{ "kind": "room", "level": 100, "duration": 30,
  "enemies": [ { "unit": "Lancer", "count": 6 }, { "unit": "Butcher", "count": 4 } ] }
```

## What's not simulated yet

Reports list these where they matter, so a result never silently leaves them out:
- Orbs come from kills only, at the wiki's drop rates, and regular enemies drop no health
  orbs. Vacuum, Zenurik, squadmates and dispensers aren't simulated (`energy_per_s` covers
  outside energy).
- Finishers and mercy kills (Exodia Might, Arcane Ultimatum/Trickery/Escapist link to
  nothing).
- Blast, Bind and some faction procs on you.
- Warframes without scripts. 19 frames and 56 abilities are scripted; ask Claude
  *"which frames are scripted?"*. The frame search lists the Helminth abilities it could
  not compare.
- Augments. The frame search doesn't try them yet.
- Anything marked Assumed is a guess until you test it. `thicc rules --assumed` lists them.
