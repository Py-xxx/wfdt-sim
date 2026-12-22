// Stored runs. A fight is replayed with its seed for the full report:
// distributions, DPS over time, uptimes, energy and ammo, survival.
import { useMemo } from "react";
import { Area, AreaChart, Bar as RBar, BarChart, CartesianGrid, XAxis, YAxis } from "recharts";
import { api, usePoll, type Json, type RunRow, type Spread } from "@/lib/api";
import { useNav } from "@/lib/nav";
import { Bar, Empty, ErrorBox, PageHeader, RuleBadge, Section, SpreadText, Stat, Tag } from "@/components/bits";
import { Abilities, Companion, Incoming } from "@/components/fight";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Skeleton } from "@/components/ui/skeleton";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { ChartContainer, ChartTooltip, ChartTooltipContent, type ChartConfig } from "@/components/ui/chart";
import { num, objectiveLabel, objectiveValue, pct, secs, when } from "@/lib/format";
import { cn } from "@/lib/utils";

export function Results() {
  const { route, go } = useNav();
  const list = usePoll(() => api.runs(undefined, 300), 4000);
  const runs = list.data ?? [];
  const selected = typeof route.id === "number" ? route.id : runs[0]?.id;
  return (
    <div className="flex h-full flex-col">
      <PageHeader title="Results">
        <span className="text-muted-foreground">fights are replayed from their seed</span>
      </PageHeader>
      <div className="grid min-h-0 flex-1 grid-cols-[360px_1fr]">
        <ScrollArea className="border-r border-sidebar-border bg-[#0c0f14]">
          <ErrorBox error={list.error} />
          {runs.length === 0 && !list.loading && <Empty>No runs yet. Claude stores one per evaluate_build.</Empty>}
          <ul className="flex flex-col gap-0.5 p-2">
            {runs.map((r) => (
              <RunLine key={r.id} r={r} active={r.id === selected} onClick={() => go({ screen: "results", id: r.id })} />
            ))}
          </ul>
        </ScrollArea>
        <div className="min-h-0">{selected != null ? <RunDetail key={selected} id={selected} /> : <Empty>Select a run</Empty>}</div>
      </div>
    </div>
  );
}

function RunLine({ r, active, onClick }: { r: RunRow; active: boolean; onClick: () => void }) {
  const s = r.summary ?? {};
  const sc = r.scenario ?? {};
  return (
    <li
      onClick={onClick}
      className={cn(
        "chs cursor-pointer border-l-2 px-3 py-2",
        active ? "border-primary bg-card" : "border-transparent hover:bg-card/60",
      )}
    >
      <div className="flex items-baseline gap-2">
        <span className="num text-[11px] text-muted-foreground">#{r.id}</span>
        <span className={cn("truncate font-medium", active ? "text-heading" : "text-[#c9ced8]")}>{r.weapon ?? r.kind}</span>
        {r.warframe && <span className="truncate text-muted-foreground">· {r.warframe}</span>}
        <span className="ml-auto text-[11px] text-muted-foreground">{when(r.created_at)}</span>
      </div>
      <div className="mt-0.5 flex items-baseline gap-2 text-[12px]">
        <span className="text-muted-foreground">
          {r.kind === "evaluate" ? `${sc.kind ?? ""} L${sc.level ?? "?"}${sc.steel_path ? " SP" : ""}` : r.kind}
        </span>
        {s.objective && (
          <span className="num ml-auto">
            {objectiveLabel(s.objective)} {objectiveValue(s.objective, s.median)}
          </span>
        )}
        {s.survival_chance != null && (
          <span className={cn("num", s.survival_chance < 0.95 ? "text-[#f2b56a]" : "text-[#86dda9]")}>
            {pct(s.survival_chance)}
          </span>
        )}
      </div>
    </li>
  );
}

function RunDetail({ id }: { id: number }) {
  const { go } = useNav();
  const run = usePoll(() => api.runReport(id), 0, id);
  if (run.loading)
    return (
      <div className="space-y-3 p-4">
        <Skeleton className="h-8 w-64" />
        <Skeleton className="h-24" />
        <Skeleton className="h-56" />
      </div>
    );
  if (run.error) return <div className="p-4"><ErrorBox error={run.error} /></div>;
  const v = run.data;
  if (!v.report) {
    return (
      <div className="space-y-3 p-4">
        <h2 className="text-[15px] font-semibold">
          Run {v.id} · {v.kind}
        </h2>
        <p className="text-muted-foreground">This run came from a job; its ranked builds are on the Jobs screen.</p>
        {v.input?.weapon && <p>{v.input.weapon}</p>}
        {v.job !== undefined && (
          <Button variant="outline" size="sm" onClick={() => go({ screen: "jobs" })}>
            Open Jobs
          </Button>
        )}
      </div>
    );
  }
  return <Report v={v} />;
}

function Report({ v }: { v: Json }) {
  const r = v.report;
  const h = v.headline ?? {};
  const sc = r.scenario ?? {};
  const s = r.survival;
  const enemies = (sc.enemies ?? []).map((e: Json) => `${e.count}× ${e.unit}${e.eximus ? " Eximus" : ""}`).join(", ");
  return (
    <ScrollArea className="h-full">
      <div className="space-y-4 px-7 py-5">
        <div className="flex flex-col gap-1.5 border-b border-sidebar-border pb-4">
          <span className="cap text-[12px] font-semibold text-primary">
            Fight #{v.id} · replayed from seed {r.seed}
          </span>
          <h2 className="cap text-[30px] leading-none font-bold text-heading">
            {r.weapon}
            {v.input?.build?.frame?.warframe && (
              <span className="font-semibold text-muted-foreground"> · {v.input.build.frame.warframe}</span>
            )}
          </h2>
          <span className="text-[13px] text-muted-foreground">
            {r.attack} · {sc.kind} · level {sc.level}
            {sc.steel_path ? " Steel Path" : ""} · {enemies} · {r.runs} runs
          </span>
          {v.data_changed && <Tag tone="assumed" className="self-start">game data changed since this run</Tag>}
        </div>
        <div className="grid grid-cols-3 gap-2 xl:grid-cols-6">
          <Stat
            label={objectiveLabel(h.objective)}
            value={objectiveValue(h.objective, h.median)}
            sub={`${objectiveValue(h.objective, h.p10)} – ${objectiveValue(h.objective, h.p90)}`}
            lead
          />
          <Stat label="Burst DPS" value={num(r.burst_dps.median)} sub={`${num(r.burst_dps.p10)} – ${num(r.burst_dps.p90)}`} />
          <Stat
            label="Sustained DPS"
            value={num(r.sustained_dps.median)}
            sub={`${num(r.sustained_dps.p10)} – ${num(r.sustained_dps.p90)}`}
          />
          <Stat label="Kills" value={num(r.kills.median)} sub={`${num(r.kills_per_minute.median)} / min`} />
          {sc.kind !== "dummy" && (
            <Stat
              label="Cleared"
              value={pct(r.cleared_share)}
              sub={r.clear_time ? `in ${secs(r.clear_time.median)}` : `not in ${sc.duration} s`}
            />
          )}
          {s && (
            <Stat
              label="Survival"
              value={pct(s.survival_chance)}
              sub={s.time_to_death ? `dies at ${secs(s.time_to_death.median)}` : "lived every run"}
              tone={s.survival_chance < 0.95 ? "text-[#f2b56a]" : "text-[#86dda9]"}
            />
          )}
        </div>
        <div className="grid grid-cols-1 gap-3 xl:grid-cols-2">
          <Timeline values={r.timeline ?? []} />
          <Distributions histograms={r.histograms ?? {}} />
        </div>
        {s && <Survival s={s} />}
        {r.incoming && <Incoming inc={r.incoming} />}
        {(r.companion || r.frame?.abilities) && (
          <div className={cn("grid grid-cols-1 gap-3", r.companion && r.frame?.abilities && "xl:grid-cols-2")}>
            {r.companion && <Companion c={r.companion} name={v.input?.build?.companion?.name} />}
            {r.frame?.abilities && <Abilities abilities={r.frame.abilities} />}
          </div>
        )}
        {(r.weapons || r.combo || r.enemies_per_swing || r.heavy) && <Loadout r={r} build={v.input?.build} />}
        <div className="grid grid-cols-1 gap-3 xl:grid-cols-2">
          <DamageSources sources={r.damage_by_source ?? {}} total={r.total_damage?.median ?? 0} />
          <Uptimes uptime={r.buff_uptime ?? {}} stacks={r.buff_stacks ?? {}} />
        </div>
        <div className="grid grid-cols-1 gap-3 xl:grid-cols-2">
          <Resources r={r} />
          <Enemies r={r} />
        </div>
        <Assumptions r={r} />
      </div>
    </ScrollArea>
  );
}

const dpsConfig = { dps: { label: "DPS (median)", color: "var(--chart-1)" } } satisfies ChartConfig;

function Timeline({ values }: { values: number[] }) {
  const data = values.map((dps, t) => ({ t, dps }));
  return (
    <Section title="Damage per second over the fight">
      {data.length === 0 ? (
        <Empty>No timeline</Empty>
      ) : (
        <ChartContainer config={dpsConfig} className="h-56 w-full">
          <AreaChart data={data} margin={{ left: 4, right: 8, top: 4 }}>
            <CartesianGrid vertical={false} />
            <XAxis dataKey="t" tickLine={false} axisLine={false} tickFormatter={(t) => `${t}s`} minTickGap={24} />
            <YAxis tickLine={false} axisLine={false} width={48} tickFormatter={(v) => num(v)} />
            <ChartTooltip content={<ChartTooltipContent labelFormatter={(_, p) => `${p?.[0]?.payload?.t ?? ""} s`} />} />
            <Area dataKey="dps" type="stepAfter" fill="var(--color-dps)" fillOpacity={0.16} stroke="var(--color-dps)" isAnimationActive={false} />
          </AreaChart>
        </ChartContainer>
      )}
    </Section>
  );
}

const histConfig = { count: { label: "Runs", color: "var(--chart-2)" } } satisfies ChartConfig;

function Distributions({ histograms }: { histograms: Record<string, Json> }) {
  const keys = Object.keys(histograms);
  const order = (k: string) => (k === "clear_time" ? 0 : k.startsWith("time_to_kill") ? 1 : k === "time_to_death" ? 2 : 3);
  keys.sort((a, b) => order(a) - order(b));
  return (
    <Section title="Distributions across runs">
      {keys.length === 0 ? (
        <Empty>No distributions in this report</Empty>
      ) : (
        <div className="grid grid-cols-2 gap-3">
          {keys.slice(0, 4).map((k) => (
            <Histo key={k} name={k} h={histograms[k]} />
          ))}
        </div>
      )}
    </Section>
  );
}

function Histo({ name, h }: { name: string; h: { lo: number; hi: number; counts: number[] } }) {
  const step = (h.hi - h.lo) / h.counts.length;
  const timeLike = !name.includes("dps");
  const fmt = (x: number) => (timeLike ? secs(x) : num(x));
  const data = h.counts.map((count, i) => ({ x: h.lo + step * (i + 0.5), count }));
  const label = name.replace(/_/g, " ").replace("sustained dps", "sustained DPS");
  return (
    <div>
      <div className="mb-1 truncate text-[11px] text-muted-foreground">{label}</div>
      <ChartContainer config={histConfig} className="h-28 w-full">
        <BarChart data={data} margin={{ left: 0, right: 0, top: 2, bottom: 0 }}>
          <XAxis dataKey="x" tickLine={false} axisLine={false} tickFormatter={fmt} minTickGap={28} fontSize={10} />
          <ChartTooltip content={<ChartTooltipContent labelFormatter={(_, p) => fmt(p?.[0]?.payload?.x ?? 0)} />} />
          <RBar dataKey="count" fill="var(--color-count)" radius={1} isAnimationActive={false} />
        </BarChart>
      </ChartContainer>
    </div>
  );
}

function Survival({ s }: { s: Json }) {
  const d = s.defense ?? {};
  const attackers = Object.entries(s.attackers ?? {}) as [string, Json][];
  return (
    <Section title="Survival · enemies shoot back">
      <div className="grid grid-cols-3 gap-2 xl:grid-cols-6">
        <Stat label="EHP" value={num(s.ehp)} sub={`${num(d.health)} hp · ${num(d.shield)} sh · ${num(d.armor)} armor`} />
        <Stat label="Damage taken" value={num(s.damage_taken.median)} sub={range(s.damage_taken)} />
        <Stat label="Incoming DPS" value={num(s.incoming_dps.median)} sub={range(s.incoming_dps)} />
        <Stat label="Lowest health" value={num(s.lowest_health.median)} sub={range(s.lowest_health)} />
        <Stat
          label="Hits taken"
          value={num(s.hits_taken.median)}
          sub={`${num(s.hits_blocked.median)} blocked · of ${num(s.enemy_attacks.median)} attacks`}
        />
        <Stat
          label="Shield gates"
          value={num(s.shield_gates.median)}
          sub={s.disarmed?.median > 0 ? `${num(s.disarmed.median)} attacks disarmed` : undefined}
        />
      </div>
      {s.time_to_death && s.survival_chance < 0.5 && (
        <p className="mt-2 text-[12px] text-[#f2b56a]">
          Cheeks clapped at {secs(s.time_to_death.median)} in {pct(1 - s.survival_chance)} of runs.
        </p>
      )}
      {attackers.length > 0 && (
        <Table className="mt-3">
          <TableHeader>
            <TableRow>
              <TableHead>Attacker</TableHead>
              <TableHead>Attack</TableHead>
              <TableHead className="text-right">Per hit</TableHead>
              <TableHead className="text-right">Every</TableHead>
              <TableHead className="text-right">Magazine</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {attackers.map(([k, g]) => (
              <TableRow key={k}>
                <TableCell>{k}</TableCell>
                <TableCell className="text-muted-foreground">
                  {g.attack}
                  {g.weapon && ` (${g.weapon})`}
                  {g.melee && " · melee"}
                </TableCell>
                <TableCell className="num text-right">
                  {num(g.other + g.toxin)}
                  {g.pellets > 1 && ` ×${g.pellets}`}
                </TableCell>
                <TableCell className="num text-right">{secs(g.interval)}</TableCell>
                <TableCell className="num text-right">
                  {g.magazine ?? "—"} {g.magazine && <span className="text-muted-foreground">· {secs(g.reload)}</span>}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
      <p className="mt-2 text-[11px] text-muted-foreground">
        Enemy fire rates are borrowed from the player weapons and the share of fire that lands is a realism setting:
        both are assumed until a Simulacrum incoming-damage test measures them.
      </p>
    </Section>
  );
}

const range = (s: Spread) => `${num(s.p10)} – ${num(s.p90)}`;

const ROLE_ORDER = ["main", "primary", "secondary", "melee"];

/** Per-weapon shares of a loadout fight, the melee combo and the sweep. */
function Loadout({ r, build }: { r: Json; build?: Json }) {
  const by = Object.entries(r.weapons?.by_weapon ?? {}) as [string, Json][];
  by.sort((a, b) => ROLE_ORDER.indexOf(a[0]) - ROLE_ORDER.indexOf(b[0]));
  const name = (role: string) => (role === "main" ? r.weapon : build?.loadout?.[role]?.weapon) ?? role;
  const c = r.combo;
  const eps = r.enemies_per_swing;
  const h = r.heavy;
  const heavyAt = build?.heavy_at ?? build?.loadout?.melee?.heavy_at;
  return (
    <Section title={by.length > 0 ? "Loadout · who did the work" : "Melee"}>
      {by.length > 0 && (
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Weapon</TableHead>
              <TableHead>Share of damage</TableHead>
              <TableHead className="text-right">Damage</TableHead>
              <TableHead className="text-right">Kills</TableHead>
              <TableHead className="text-right">Shots</TableHead>
              <TableHead className="text-right">Held</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {by.map(([role, w]) => (
              <TableRow key={role}>
                <TableCell>
                  {name(role)}
                  <span className="ml-1 text-[11px] text-muted-foreground">{role}</span>
                </TableCell>
                <TableCell className="w-56">
                  <div className="flex items-center gap-2">
                    <Bar value={w.share.median} />
                    <span className="num w-10 text-right text-[12px]">{pct(w.share.median)}</span>
                  </div>
                </TableCell>
                <TableCell className="text-right">
                  <SpreadText s={w.damage} />
                </TableCell>
                <TableCell className="num text-right">{num(w.kills.median)}</TableCell>
                <TableCell className="num text-right">{num(w.shots.median)}</TableCell>
                <TableCell className="num text-right">{pct(w.held.median)}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
      <div className="mt-3 grid grid-cols-2 gap-2 xl:grid-cols-4">
        {r.weapons && <Stat label="Swaps" value={num(r.weapons.swaps.median)} sub={range(r.weapons.swaps)} />}
        {c && <Stat label="Combo peak" value={num(c.peak.median)} sub={range(c.peak)} />}
        {c && (
          <Stat
            label="Combo multiplier"
            value={`×${num(c.multiplier_avg.median)}`}
            sub="averaged over the fight"
          />
        )}
        {eps && (
          <Stat
            label="Enemies per swing"
            value={num(eps.median)}
            sub={`${range(eps)} · arc ${r.realism?.melee_arc ?? 180}°`}
          />
        )}
        {h && <Stat label="Heavy attacks" value={num(h.count.median)} sub={range(h.count)} />}
        {h && (
          <Stat
            label="Heavy combo"
            value={`×${num(h.multiplier_avg.median)}`}
            sub={heavyAt != null ? `heavy at ${heavyAt} combo` : "average multiplier"}
          />
        )}
        {h && (
          <Stat label="Heavy share" value={pct(h.damage_share.median)} sub="of all damage, hits only" />
        )}
      </div>
    </Section>
  );
}

function DamageSources({ sources, total }: { sources: Record<string, Spread>; total: number }) {
  const rows = Object.entries(sources).sort((a, b) => b[1].median - a[1].median);
  return (
    <Section title="Damage by source">
      <Table>
        <TableBody>
          {rows.map(([k, sp]) => (
            <TableRow key={k}>
              <TableCell className="w-40">{k}</TableCell>
              <TableCell>
                <Bar value={total > 0 ? sp.median / total : 0} />
              </TableCell>
              <TableCell className="num w-36 text-right">
                {num(sp.median)} <span className="text-muted-foreground">{total > 0 && pct(sp.median / total)}</span>
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </Section>
  );
}

function Uptimes({ uptime, stacks }: { uptime: Record<string, Spread>; stacks: Record<string, Spread> }) {
  const rows = Object.entries(uptime);
  return (
    <Section title="Uptime of triggered mods, arcanes and casts">
      {rows.length === 0 ? (
        <Empty>Nothing triggered</Empty>
      ) : (
        <Table>
          <TableBody>
            {rows.map(([k, sp]) => (
              <TableRow key={k}>
                <TableCell className="w-48">{k}</TableCell>
                <TableCell>
                  <Bar value={sp.median} />
                </TableCell>
                <TableCell className="num w-36 text-right">
                  {pct(sp.median)}
                  {stacks[k] && stacks[k].median !== sp.median && (
                    <span className="text-muted-foreground"> · {num(stacks[k].median)} stacks</span>
                  )}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
    </Section>
  );
}

function Resources({ r }: { r: Json }) {
  const a = r.ammo ?? {};
  const f = r.frame;
  return (
    <Section title="Energy and ammo">
      <Table>
        <TableBody>
          <Line label="Accuracy" s={r.accuracy} fmt={pct} />
          <Line label="Shots" s={a.shots} />
          <Line label="Rounds used" s={a.rounds_used} />
          <Line label="Rounds picked up" s={a.rounds_picked_up} />
          <Line label="Reloads" s={a.reloads} />
          {a.out_of_ammo_share > 0 && (
            <TableRow>
              <TableCell>Out of ammo</TableCell>
              <TableCell className="num text-right text-[#f2b56a]">
                {pct(a.out_of_ammo_share)} of runs{a.out_of_ammo_at && ` at ${secs(a.out_of_ammo_at.median)}`}
              </TableCell>
            </TableRow>
          )}
          {f && (
            <>
              <Line label="Energy spent" s={f.energy_spent} />
              <Line label="Waiting on energy" s={f.energy_wait} fmt={secs} />
              <Line label="Channel drops" s={f.channel_drops} />
              {Object.entries(f.casts ?? {}).map(([k, s]) => (
                <Line key={k} label={`Casts: ${k}`} s={s as Spread} />
              ))}
              {Object.entries(f.enemy_events ?? {}).map(([k, s]) => (
                <Line key={k} label={k} s={s as Spread} />
              ))}
            </>
          )}
        </TableBody>
      </Table>
    </Section>
  );
}

function Line({ label, s, fmt = num }: { label: string; s?: Spread; fmt?: (v: number) => string }) {
  if (!s) return null;
  return (
    <TableRow>
      <TableCell>{label}</TableCell>
      <TableCell className="text-right">
        <SpreadText s={s} fmt={fmt} />
      </TableCell>
    </TableRow>
  );
}

function Enemies({ r }: { r: Json }) {
  const ttk = r.time_to_kill ?? {};
  return (
    <Section title="Enemies · how thicc?">
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>Unit</TableHead>
            <TableHead className="text-right">Health</TableHead>
            <TableHead className="text-right">Shield</TableHead>
            <TableHead className="text-right">Armor</TableHead>
            <TableHead className="text-right">Time to kill</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {(r.enemies ?? []).map((e: Json) => (
            <TableRow key={e.name + e.eximus}>
              <TableCell>
                {e.name}
                <span className="ml-1 text-[11px] text-muted-foreground">
                  {e.faction} L{e.level}
                  {e.eximus && " Eximus"}
                </span>
              </TableCell>
              <TableCell className="num text-right">{num(e.health)}</TableCell>
              <TableCell className="num text-right">{num(e.shield)}</TableCell>
              <TableCell className="num text-right">
                {num(e.armor)}
                {e.overguard > 0 && <div className="text-[11px] text-muted-foreground">{num(e.overguard)} OG</div>}
              </TableCell>
              <TableCell className="text-right">
                <SpreadText s={ttk[e.name]} fmt={secs} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </Section>
  );
}

function Assumptions({ r }: { r: Json }) {
  const assumed: Json[] = r.rules?.assumed ?? [];
  const notes: string[] = r.notes ?? [];
  const used = useMemo(() => (r.rules?.used ?? []).length, [r]);
  const { go } = useNav();
  if (assumed.length === 0 && notes.length === 0) return null;
  return (
    <Section title={`Rules and notes · ${used} rules used, ${assumed.length} ass-umed`}>
      <div className="space-y-1.5">
        {assumed.map((a) => (
          <button
            key={a.id}
            onClick={() => go({ screen: "mechanics", id: a.id })}
            className="flex w-full cursor-pointer items-start gap-2 text-left hover:text-heading"
          >
            <RuleBadge status={a.status ?? "Assumed"} />
            <span className="font-mono text-[12px]">{a.id}</span>
            <span className="text-[12px] text-muted-foreground">{a.statement}</span>
          </button>
        ))}
      </div>
      {notes.length > 0 && (
        <ul className="mt-3 list-disc space-y-0.5 pl-4 text-[12px] text-muted-foreground">
          {notes.map((n, i) => (
            <li key={i}>{n}</li>
          ))}
        </ul>
      )}
    </Section>
  );
}
