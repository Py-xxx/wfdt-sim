// The in-game test guide's tests (docs/in-game-test-guide.md, with setups
// from docs/simulacrum-test-pack.md) as plan presets. Each fills the plan
// form; the user picks the saved build they actually bring.

export type BuildNeed = "frame" | "melee" | "companion" | "any";

export interface TestPreset {
  key: string;
  label: string;
  /** What to do and bring, shown when the preset is picked. */
  how: string;
  rule: string | null;
  need: BuildNeed;
  scenario: object;
  observe: string[];
  realism: { preset: string; [k: string]: unknown } | null;
}

const lancerRoom = (unit: string, count: number) => ({
  kind: "room",
  level: 100,
  duration: 20,
  enemies: [{ unit, count }],
});

const FIRE = [
  "fight.incoming.shots_per_enemy_10s",
  "fight.incoming.hits_per_10s",
  "fight.incoming.damage_per_hit",
  "fight.incoming.time_to_down",
];

export const PRESETS: TestPreset[] = [
  {
    key: "lancer",
    label: "Lancer fire",
    how:
      "Rhino (or your frame), no abilities. 3 Lancers at level 100, AI on. Stand still in the open for 10 s without " +
      "shooting. Count shots per Lancer, hits taken, shield + health lost per hit, and time to be downed. " +
      "Repeat while moving to check enemy.player_movement.",
    rule: "enemy.burst_fire",
    need: "frame",
    scenario: lancerRoom("Lancer", 3),
    observe: FIRE,
    realism: { preset: "good", player_movement: 0 },
  },
  {
    key: "gunner",
    label: "Heavy Gunner fire",
    how:
      "Same setup with 2 Heavy Gunners at level 100, AI on. Checks the empty-the-magazine behaviour and the heavy " +
      "aim curve.",
    rule: "enemy.aim_graph",
    need: "frame",
    scenario: lancerRoom("Heavy Gunner", 2),
    observe: FIRE,
    realism: { preset: "good", player_movement: 0 },
  },
  {
    key: "butcher",
    label: "Butcher swings",
    how:
      "Same setup with 4 Butchers at level 100, AI on. Count swings per Butcher per 10 s once they reach you, the " +
      "share that land, and the time from spawn until the first one reaches you.",
    rule: "enemy.melee_timing",
    need: "frame",
    scenario: lancerRoom("Butcher", 4),
    observe: [
      "fight.incoming.shots_per_enemy_10s",
      "fight.incoming.hit_share",
      "fight.incoming.damage_per_hit",
      "fight.incoming.time_to_down",
    ],
    realism: { preset: "good", player_movement: 0 },
  },
  {
    key: "melee_arc",
    label: "Melee arc",
    how:
      "Your melee (Nikana Prime in the guide), no Range mods. 12 frozen Lancers at level 30 in a clump; stand at " +
      "the edge facing them. Count enemies hit per light swing over 10 swings and give the median. A single " +
      "measured arc can be stored under Measured values instead.",
    rule: "melee.sweep_arc",
    need: "melee",
    scenario: { kind: "room", level: 30, duration: 20, enemies: [{ unit: "Lancer", count: 12 }] },
    observe: ["fight.enemies_per_swing"],
    realism: { preset: "good", enemy_ai: false },
  },
  {
    key: "companion_rate",
    label: "Companion attack rate",
    how:
      "Your companion with no precepts, one Lancer at level 30, AI off, 30 s. Count the companion's attacks and " +
      "give attacks per 10 s.",
    rule: "companion.attack_rate",
    need: "companion",
    scenario: { kind: "dummy", level: 30, duration: 30, enemies: [{ unit: "Lancer" }] },
    observe: ["fight.companion.attacks_per_10s"],
    realism: { preset: "good", enemy_ai: false },
  },
  {
    key: "companion_aggro",
    label: "Companion aggro",
    how:
      "Same companion, 4 Lancers at level 100 with AI on, 20 s. Count the hits the companion takes and how often it " +
      "goes down.",
    rule: "companion.aggro",
    need: "companion",
    scenario: lancerRoom("Lancer", 4),
    observe: ["fight.companion.hits_taken", "fight.companion.downs"],
    realism: { preset: "good" },
  },
  {
    key: "abilities",
    label: "Ability numbers",
    how:
      "The frame you test, casting as you play, 8 Lancers at level 100. Pick the readings that matter (Magnetize " +
      "stored damage, Immolation full heat, Spores peak and bursts, cast times) and remove the rest before planning.",
    rule: null,
    need: "frame",
    scenario: { kind: "room", level: 100, duration: 30, enemies: [{ unit: "Lancer", count: 8 }] },
    observe: ["fight.frame.abilities."],
    realism: { preset: "good" },
  },
];
