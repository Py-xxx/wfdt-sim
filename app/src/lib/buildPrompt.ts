// The "New Build" request: what the user picks in the dialog, turned into a
// prompt for any Claude Code session. The prompt says where the project and
// its data are, which thicc-mcp tools to use and in what order, and the
// project's rules (real data, realistic play, the user commits).

export type Goal = "frame" | "weapon" | "loadout";
export type Focus = "clear" | "single" | "dps" | "survival" | "balanced";
export type Faction = "Grineer" | "Corpus" | "Infested" | "Murmur" | "mixed";
export type Content = "star_chart" | "sp100" | "sp_scaling" | "custom";
export type Mission = "exterminate" | "survival" | "defense" | "disruption" | "boss" | "any";
export type Energy = "solo" | "zenurik" | "squad";
export type WeaponPick = "mine" | "compare" | "claude";

export interface BuildRequest {
  goal: Goal;
  warframe: string;
  casts: string;
  helminth: boolean;
  shards: boolean;
  primary: string;
  secondary: string;
  melee: string;
  weaponPick: WeaponPick;
  weaponMods: string;
  companion: string;
  focus: Focus;
  faction: Faction;
  content: Content;
  levels: string;
  mission: Mission;
  realism: "casual" | "good" | "perfect";
  energy: Energy;
  minSurvival: number;
  maxForma: string;
  exclude: string;
  saveAs: string;
  notes: string;
}

export const emptyRequest: BuildRequest = {
  goal: "frame",
  warframe: "",
  casts: "",
  helminth: true,
  shards: true,
  primary: "",
  secondary: "",
  melee: "",
  weaponPick: "mine",
  weaponMods: "",
  companion: "",
  focus: "balanced",
  faction: "Grineer",
  content: "sp_scaling",
  levels: "",
  mission: "survival",
  realism: "good",
  energy: "solo",
  minSurvival: 95,
  maxForma: "",
  exclude: "",
  saveAs: "",
  notes: "",
};

export const goals: [Goal, string][] = [
  ["frame", "Warframe build"],
  ["weapon", "Weapon build"],
  ["loadout", "Full loadout"],
];

export const focuses: [Focus, string, string][] = [
  ["clear", "Clear speed", "rooms of enemies dead fastest (clear_time)"],
  ["single", "Single target", "bosses and tanky enemies (time_to_kill)"],
  ["dps", "Sustained damage", "damage per second over the whole fight (sustained_dps)"],
  ["survival", "Survival first", "never dies at the target levels; damage second"],
  ["balanced", "Balanced", "fast clears, but must survive every level"],
];

export const contents: [Content, string, number[]][] = [
  ["star_chart", "Star Chart (level 30–60)", [30, 60]],
  ["sp100", "Steel Path, level 100", [100]],
  ["sp_scaling", "Steel Path scaling (100 / 200 / 300)", [100, 200, 300]],
  ["custom", "Custom levels", []],
];

export const missions: [Mission, string, string][] = [
  ["exterminate", "Exterminate", "a few rooms, then done"],
  ["survival", "Survival", "waves keep coming; long fights"],
  ["defense", "Defense", "waves walking in toward an objective"],
  ["disruption", "Disruption", "waves with tankier enemies"],
  ["boss", "Boss / single target", "one tough enemy"],
  ["any", "Any", "a mix"],
];

export const energies: [Energy, string, string][] = [
  ["solo", "Solo, no extra energy", "only the frame's own regen, mods, arcanes and orbs"],
  ["zenurik", "Zenurik focus", "Energizing Dash, about +5 energy/s while it lasts"],
  ["squad", "Squad", "teammates' Energy Siphon, orbs and energy abilities"],
];

const levelsOf = (r: BuildRequest): number[] => {
  if (r.content !== "custom") return contents.find((c) => c[0] === r.content)?.[2] ?? [];
  return r.levels
    .split(/[\s,/]+/)
    .map(Number)
    .filter((n) => Number.isFinite(n) && n > 0);
};

const list = (s: string) =>
  s
    .split(/[\n,]+/)
    .map((x) => x.trim())
    .filter(Boolean);

const objective = (f: Focus, m: Mission) =>
  f === "single" || m === "boss" ? "time_to_kill" : f === "dps" ? "sustained_dps" : "clear_time";

export function buildPrompt(r: BuildRequest, repo: string | null, db: string | null): string {
  const levels = levelsOf(r);
  const steel = r.content !== "star_chart" && !(r.content === "custom" && levels.every((l) => l < 100));
  const focus = focuses.find((f) => f[0] === r.focus)!;
  const mission = missions.find((m) => m[0] === r.mission)!;
  const energy = energies.find((e) => e[0] === r.energy)!;
  const weapons = [
    r.primary && `primary ${r.primary}`,
    r.secondary && `secondary ${r.secondary}`,
    r.melee && `melee ${r.melee}`,
  ].filter(Boolean) as string[];
  const out: string[] = [];
  const say = (s = "") => out.push(s);

  say("# New Warframe build request (Dummy Thicc)");
  say();
  say(
    "Use the Dummy Thicc Warframe build simulator to find this build. It is a local Rust engine with an MCP " +
      "server (`thicc-mcp`, usually connected as `dummy-thicc`), a CLI (`thicc`) and a desktop app, all " +
      "reading one SQLite database built from the game's Public Export and the wiki.",
  );
  say();
  say("## Where things are");
  say(`- Project folder: ${repo ? `\`${repo}\`` : "the MaximumPenetration repository on this machine"}`);
  if (db) say(`- Database: \`${db}\``);
  say(
    "- Read `AGENTS.md` in the project folder first: it has the working rules, the code map, what is " +
      "simulated, what is assumed, and the known gaps. `GUIDE.md` shows how the tools are used.",
  );
  say(
    "- If the `dummy-thicc` MCP tools are not in this session, use the CLI instead " +
      "(`target/release/thicc`, e.g. `thicc loadout <request.json>`, `thicc sim`), or tell me to connect " +
      "the server (`.mcp.json`, see GUIDE.md section 4). Never guess numbers without the simulator.",
  );
  say();
  say("## What I want");
  const goal = goals.find((g) => g[0] === r.goal)![1];
  say(`- **Goal:** ${goal}.`);
  if (r.goal !== "weapon") {
    say(`- **Warframe:** ${r.warframe || "pick the frame that fits best and explain why"}.`);
    if (r.casts.trim()) say(`- **Abilities to cast:** ${list(r.casts).join(", ")}.`);
    say(
      `- **Helminth:** ${r.helminth ? "search it (`frame_search.helminth`)" : "no Helminth, keep the frame's own abilities"}. ` +
        `**Archon Shards:** ${r.shards ? "yes" : "no"}.`,
    );
  }
  if (weapons.length) {
    const how =
      r.weaponPick === "compare"
        ? "compare them and keep the best"
        : r.weaponPick === "claude"
          ? "these are ideas; suggest better ones if the simulator says so"
          : "use these and optimize their mods";
    say(`- **Weapons:** ${weapons.join(", ")} (${how}).`);
  } else {
    say("- **Weapons:** pick strong ones for this content and justify the choice with simulations.");
  }
  if (r.weaponMods.trim())
    say(`- **Weapon mods I already run (keep these, optimize the rest):** ${list(r.weaponMods).join(", ")}.`);
  if (r.goal === "loadout" || r.companion)
    say(`- **Companion:** ${r.companion || "compare a few companions and search their mods (`companion_search`)"}.`);
  say(`- **How it should perform:** ${focus[1]}: ${focus[2]}.`);
  say(
    `- **Content:** ${steel ? "Steel Path" : "normal Star Chart"} ${r.faction === "mixed" ? "mixed factions" : r.faction}, ` +
      `levels ${levels.length ? levels.join(" / ") : "(pick sensible ones)"}; mission type ${mission[1]} (${mission[2]}).`,
  );
  say(
    `- **Survival:** at least ${r.minSurvival}% of runs survive at every level (\`min_survival\` ${(r.minSurvival / 100).toFixed(2)}).` +
      (r.focus === "survival" ? " Survival matters more than speed here." : ""),
  );
  say(`- **Play realism:** the \`${r.realism}\` preset.`);
  say(`- **Energy:** ${energy[1]} (${energy[2]}).`);
  if (r.maxForma.trim()) say(`- **Forma:** at most ${r.maxForma.trim()} per item.`);
  if (r.exclude.trim()) say(`- **Never use:** ${list(r.exclude).join(", ")}.`);
  if (r.notes.trim()) {
    say();
    say("## My notes");
    say(r.notes.trim());
  }
  say();
  say("## How to do it");
  say(
    "1. Confirm every name with `search_items` / `get_item` (weapons, frame, companion, mods). For the frame, " +
      "check its abilities with `get_ability` and `list_scripts`: only scripted abilities act in fights. Say " +
      "so if something I asked for isn't scripted.",
  );
  say(
    `2. Build the scenario: ${steel ? '`"steel_path": true`, ' : ""}${r.faction} enemies that fit a ${mission[1]} mission ` +
      `(\`query_data\` lists enemies), \`"kind": "room"\` with waves for long missions or \`"single_target"\` for ` +
      `bosses, and realism \`"${r.realism}"\`.` +
      (r.energy === "zenurik"
        ? " Add Zenurik's energy as `realism.energy_per_s` (about 5 while it is up; say the number you use)."
        : r.energy === "squad"
          ? " Add squad energy as `realism.energy_per_s` (say the number you use and why)."
          : ""),
  );
  say(
    `3. Run \`optimize\` (it starts a job; follow it with \`job_status\`, read it with \`job_result\`) with ` +
      `objective \`${objective(r.focus, r.mission)}\`` +
      (levels.length > 1 ? `, \`"levels": [${levels.join(", ")}]\`` : "") +
      `, \`"min_survival": ${(r.minSurvival / 100).toFixed(2)}\`` +
      (r.goal !== "weapon"
        ? `, a frame with its \`casts\` and \`"frame_search": {"mods": true, "helminth": {"enabled": ${r.helminth}}, "shards": ${r.shards}, "arcanes": true${r.maxForma.trim() ? `, "max_forma": ${Number(r.maxForma) || 0}` : ""}}\``
        : "") +
      (r.goal === "loadout" && !r.companion ? ', `"companion_search"` on a few companions' : "") +
      ". Its tool description lists every field." +
      (r.goal !== "weapon" && weapons.length > 1
        ? " The frame search keeps the weapon fixed, so run it once per main weapon and compare."
        : ""),
  );
  say(
    "4. Check the winner: `explain_build` (what each mod is worth), `compare_builds` against the runner-up " +
      "and against what I run now if I gave one, and `simulate_trace` if a number looks off.",
  );
  say(
    `5. Save it with \`save_build\`${r.saveAs.trim() ? ` as "${r.saveAs.trim()}"` : " under a clear name"} so it shows ` +
      "in the app's Builds screen.",
  );
  say();
  say("## Rules (from AGENTS.md)");
  say("- Real numbers only: the Public Export, the wiki (with its `oldid`), or Simulacrum measurements.");
  say(
    "- Realistic play, not theoretical peaks. Rank on sustained numbers from the simulator, never mental math.",
  );
  say(
    "- List the **Assumed** rules the result depends on (the report names them) and which in-game test " +
      "would settle each one. Mention any known gap from AGENTS.md that could change the answer.",
  );
  say("- Don't change the code or the database beyond saving the build, and don't commit anything.");
  say();
  say("## Report back with");
  say(
    "- The build: mods per slot, arcanes, shards, Helminth, Forma and capacity, and the weapons' builds.",
  );
  say("- Its numbers at each level (time or damage, survival) next to the runner-up's.");
  say("- Why it wins, what it hinges on, and what to test in the Simulacrum to trust it.");
  return out.join("\n");
}
