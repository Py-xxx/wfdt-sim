// Saved builds: mods in slot order, what one hit does, the Warframe's stats
// and casts, an editor to change or save as, and side-by-side comparison.
import { useEffect, useMemo, useState } from "react";
import { Copy, GitCompare, Save } from "lucide-react";
import { toast } from "sonner";
import { api, usePoll, type Json, type SavedBuild } from "@/lib/api";
import { useNav } from "@/lib/nav";
import { ConfidenceBadge, Empty, ErrorBox, PageHeader, Section, Stat } from "@/components/bits";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { modName, num, objectiveLabel, objectiveValue, pct, secs, when } from "@/lib/format";
import { cn } from "@/lib/utils";

export function Builds() {
  const { route, go } = useNav();
  const list = usePoll(api.builds, 4000);
  const builds = list.data ?? [];
  const selected = typeof route.id === "string" ? route.id : builds[0]?.name;
  const current = builds.find((b) => b.name.toLowerCase() === selected?.toLowerCase());
  const [picked, setPicked] = useState<string[]>([]);
  const [comparing, setComparing] = useState(false);
  const toggle = (n: string) => setPicked((p) => (p.includes(n) ? p.filter((x) => x !== n) : [...p, n]));

  return (
    <div className="flex h-full flex-col">
      <PageHeader title="Builds">
        <Button size="sm" variant="outline" disabled={picked.length < 2} onClick={() => setComparing(true)}>
          <GitCompare /> Compare {picked.length > 0 && `(${picked.length})`}
        </Button>
      </PageHeader>
      <div className="grid min-h-0 flex-1 grid-cols-[300px_1fr]">
        <ScrollArea className="border-r">
          <ErrorBox error={list.error} />
          {builds.length === 0 && !list.loading && <Empty>No saved builds. Claude saves them with save_build.</Empty>}
          <ul>
            {builds.map((b) => (
              <li
                key={b.name}
                onClick={() => go({ screen: "builds", id: b.name })}
                className={cn(
                  "flex cursor-pointer items-center gap-2 border-b px-3 py-2 hover:bg-accent/60",
                  b.name === current?.name && "bg-accent",
                )}
              >
                <input
                  type="checkbox"
                  className="accent-[var(--primary)]"
                  checked={picked.includes(b.name)}
                  onClick={(e) => e.stopPropagation()}
                  onChange={() => toggle(b.name)}
                  title="Pick for comparison"
                />
                <div className="min-w-0 flex-1">
                  <div className="truncate font-medium">{b.name}</div>
                  <div className="truncate text-[11px] text-muted-foreground">
                    {b.weapon}
                    {b.build?.frame?.warframe && ` · ${b.build.frame.warframe}`} · {when(b.updated_at)}
                  </div>
                </div>
              </li>
            ))}
          </ul>
        </ScrollArea>
        <div className="min-h-0">
          {current ? <BuildDetail key={current.name} saved={current} onSaved={list.reload} /> : <Empty>Select a build</Empty>}
        </div>
      </div>
      <CompareDialog open={comparing} onOpenChange={setComparing} names={picked} builds={builds} />
    </div>
  );
}

function BuildDetail({ saved, onSaved }: { saved: SavedBuild; onSaved: () => void }) {
  const detail = usePoll(() => api.buildDetail(saved.build), 0, saved.updated_at);
  const d = detail.data;
  const b = d?.build ?? saved.build;
  return (
    <ScrollArea className="h-full">
      <div className="space-y-3 p-4">
        <div className="flex items-center gap-3">
          <h2 className="text-[15px] font-semibold">{saved.name}</h2>
          <span className="text-muted-foreground">
            {b.weapon}
            {b.incarnon ? " (Incarnon)" : ""}
            {b.attack ? ` · ${b.attack}` : ""}
          </span>
          <ConfidenceBadge level={d?.hit?.confidence?.level} />
        </div>
        {saved.notes && <p className="text-muted-foreground">{saved.notes}</p>}
        <ErrorBox error={detail.error} />
        <Tabs defaultValue="overview">
          <TabsList>
            <TabsTrigger value="overview">Overview</TabsTrigger>
            {b.frame && <TabsTrigger value="frame">Warframe</TabsTrigger>}
            <TabsTrigger value="edit">Edit</TabsTrigger>
          </TabsList>
          <TabsContent value="overview" className="space-y-3">
            <Slots title={`${b.weapon} mods`} mods={b.mods ?? []} slots={8} extra={b.arcanes} extraLabel="Arcane" />
            {d?.hit && !d.hit.error && <Hit hit={d.hit} />}
            {d?.hit?.error && <ErrorBox error={d.hit.error} />}
          </TabsContent>
          {b.frame && (
            <TabsContent value="frame" className="space-y-3">
              <Slots
                title={`${b.frame.warframe} mods`}
                mods={b.frame.mods ?? []}
                slots={10}
                extra={b.frame.arcanes}
                extraLabel="Arcane"
              />
              {d?.frame && !d.frame.error && <Frame f={d.frame} surv={d.survival} build={b} />}
              {d?.frame?.error && <ErrorBox error={d.frame.error} />}
            </TabsContent>
          )}
          <TabsContent value="edit">
            <Editor saved={saved} onSaved={onSaved} />
          </TabsContent>
        </Tabs>
      </div>
    </ScrollArea>
  );
}

/** Mods in slot order, empty slots shown, arcanes after. */
function Slots({ title, mods, slots, extra, extraLabel }: {
  title: string;
  mods: Json[];
  slots: number;
  extra?: Json[];
  extraLabel: string;
}) {
  const n = Math.max(slots, mods.length);
  return (
    <Section title={title}>
      <div className="grid grid-cols-4 gap-2 xl:grid-cols-5">
        {Array.from({ length: n }, (_, i) => (
          <div
            key={i}
            className={cn(
              "flex h-12 items-center rounded-md border px-2.5",
              mods[i] ? "bg-secondary" : "border-dashed text-muted-foreground",
            )}
          >
            <span className="num mr-2 text-[10px] text-muted-foreground">{i + 1}</span>
            <span className="truncate">{mods[i] ? modName(mods[i]) : "empty"}</span>
          </div>
        ))}
        {(extra ?? []).map((m, i) => (
          <div key={`x${i}`} className="flex h-12 items-center rounded-md border border-primary/30 bg-primary/5 px-2.5">
            <span className="mr-2 text-[10px] uppercase text-primary">{extraLabel}</span>
            <span className="truncate">{modName(m)}</span>
          </div>
        ))}
      </div>
    </Section>
  );
}

function Hit({ hit }: { hit: Json }) {
  const m = hit.modded ?? {};
  const t = m.timing ?? {};
  const e = hit.expected ?? {};
  return (
    <Section title={`One hit · ${hit.attack}`}>
      <div className="grid grid-cols-4 gap-2 xl:grid-cols-6">
        <Stat label="Per pellet" value={num(m.total_per_pellet)} sub={`arsenal ${num(m.arsenal_total)}`} />
        <Stat label="Multishot" value={num(m.multishot)} />
        <Stat label="Crit" value={pct(m.crit_chance)} sub={`× ${num(m.crit_multiplier)}`} />
        <Stat label="Status" value={pct(m.status_chance)} sub={`status damage +${pct(m.status_damage)}`} />
        <Stat label="Fire rate" value={num(t.fire_rate)} sub={`mag ${num(t.magazine)} · reload ${num(t.reload)} s`} />
        <Stat label="Expected / shot" value={num(e.total_health_per_shot)} sub="to health, avg crit" />
      </div>
      {m.damage_per_pellet && (
        <div className="mt-3 flex flex-wrap gap-1.5">
          {Object.entries(m.damage_per_pellet as Record<string, number>).map(([k, v]) => (
            <span key={k} className="rounded border bg-secondary px-2 py-0.5 text-[12px]">
              {k} <span className="num text-muted-foreground">{num(v)}</span>
            </span>
          ))}
          {m.elements_formed?.length > 0 && (
            <span className="ml-2 self-center text-[11px] text-muted-foreground">
              formed: {m.elements_formed.join(", ")}
            </span>
          )}
        </div>
      )}
      {hit.notes?.length > 0 && (
        <ul className="mt-3 list-disc space-y-0.5 pl-4 text-[12px] text-muted-foreground">
          {hit.notes.map((n: string, i: number) => (
            <li key={i}>{n}</li>
          ))}
        </ul>
      )}
    </Section>
  );
}

function Frame({ f, surv, build }: { f: Json; surv: Json; build: Json }) {
  const st = f.stats ?? {};
  const wa = surv?.with_abilities;
  return (
    <>
      <Section title="Stats">
        <div className="grid grid-cols-4 gap-2 xl:grid-cols-8">
          <Stat label="Strength" value={pct(st.strength)} />
          <Stat label="Duration" value={pct(st.duration)} />
          <Stat label="Range" value={pct(st.range)} />
          <Stat label="Efficiency" value={pct(st.efficiency)} />
          <Stat label="Energy" value={num(st.energy_max)} />
          <Stat label="Health" value={num(st.health)} />
          <Stat label="Shield" value={num(st.shield)} />
          <Stat label="Armor" value={num(st.armor)} sub={surv?.armor_reduction != null && `${pct(surv.armor_reduction)} DR`} />
        </div>
        {build.frame.helminth && (
          <div className="mt-2 text-[12px] text-muted-foreground">
            Helminth: {build.frame.helminth.ability} replaces {build.frame.helminth.replaces}
          </div>
        )}
        {build.frame.shards?.length > 0 && (
          <div className="mt-1 text-[12px] text-muted-foreground">Shards: {build.frame.shards.join(" · ")}</div>
        )}
      </Section>
      {surv && !surv.error && (
        <Section title="Survivability (no fight)">
          <div className="grid grid-cols-4 gap-2 xl:grid-cols-6">
            <Stat label="EHP" value={num(surv.ehp)} sub={`vs Toxin ${num(surv.ehp_vs_toxin)}`} />
            <Stat label="EHP, abilities up" value={num(wa?.ehp_vs_ranged)} sub={`vs melee ${num(wa?.ehp_vs_melee)}`} />
            <Stat label="Shield gate" value={secs(surv.shield_gate_s)} />
            <Stat label="Recharge" value={`${num(surv.shield_recharge_per_s)}/s`} sub={`full in ${secs(surv.shield_full_recharge_s)}`} />
            {wa?.heal_per_s > 0 && <Stat label="Healing" value={`${num(wa.heal_per_s)}/s`} />}
          </div>
        </Section>
      )}
      <Section title="Casts">
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Ability</TableHead>
              <TableHead className="w-24">Mode</TableHead>
              <TableHead className="w-24 text-right">Cost</TableHead>
              <TableHead className="w-28 text-right">Lasts</TableHead>
              <TableHead>Does</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {(f.casts ?? []).map((c: Json) => (
              <TableRow key={c.ability}>
                <TableCell className="font-medium">
                  {c.ability}
                  {c.helminth && <span className="ml-1 text-[11px] text-muted-foreground">(Helminth)</span>}
                </TableCell>
                <TableCell className="text-muted-foreground">{String(c.mode).replace("_", " ")}</TableCell>
                <TableCell className="num text-right">
                  {num(c.cost)}
                  {c.drain_per_s != null && <div className="text-[11px] text-muted-foreground">{num(c.drain_per_s)}/s</div>}
                </TableCell>
                <TableCell className="num text-right">{typeof c.lasts === "number" ? secs(c.lasts) : c.lasts}</TableCell>
                <TableCell className="whitespace-normal text-[12px] text-muted-foreground">{describeCast(c)}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Section>
      {f.notes?.length > 0 && (
        <Section title="Notes">
          <ul className="list-disc space-y-0.5 pl-4 text-[12px] text-muted-foreground">
            {f.notes.map((n: string, i: number) => (
              <li key={i}>{n}</li>
            ))}
          </ul>
        </Section>
      )}
    </>
  );
}

function describeCast(c: Json): string {
  const out: string[] = [];
  for (const b of c.buffs ?? []) out.push(`${b.kind} ${num(b.value)}`);
  if (c.energy_multiplier) out.push(`energy ×${num(c.energy_multiplier[0])}`);
  if (c.exalted_weapon) out.push(`exalted: ${c.exalted_weapon}`);
  for (const e of c.enemies ?? []) out.push(Object.keys(e)[0]?.toLowerCase() ?? "enemy effect");
  for (const d of c.defense ?? []) {
    const parts: string[] = [];
    if (d.damage_reduction) parts.push(`${pct(d.damage_reduction)} DR`);
    if (d.charges) parts.push(`${d.charges} charges × ${pct(d.per_charge, 1)}`);
    if (d.overguard) parts.push(`${num(d.overguard)} overguard`);
    if (d.overshield) parts.push(`${num(d.overshield)} overshield`);
    if (d.invulnerable) parts.push(`${num(d.invulnerable)} s invulnerable`);
    if (d.heal_per_s) parts.push(`heal ${num(d.heal_per_s)}/s`);
    if (d.ranged_only) parts.push("ranged only");
    out.push(parts.join(", ") || "defense");
  }
  if (c.placed) out.push("placed");
  return out.join(" · ") || "—";
}

/** JSON editor: save over this build or under a new name. */
function Editor({ saved, onSaved }: { saved: SavedBuild; onSaved: () => void }) {
  const { go } = useNav();
  const initial = useMemo(() => JSON.stringify(saved.build, null, 2), [saved.build]);
  const [text, setText] = useState(initial);
  const [name, setName] = useState(saved.name);
  const [notes, setNotes] = useState(saved.notes ?? "");
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => setText(initial), [initial]);
  let parseError: string | null = null;
  try {
    JSON.parse(text);
  } catch (e) {
    parseError = String(e);
  }
  const save = async () => {
    setBusy(true);
    setErr(null);
    try {
      await api.saveBuild(name, JSON.parse(text), notes || null);
      toast.success(name === saved.name ? `Saved "${name}"` : `Saved as "${name}"`);
      onSaved();
      go({ screen: "builds", id: name });
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Section
      title="Build JSON"
      right={
        <Button size="sm" variant="ghost" onClick={() => navigator.clipboard.writeText(text)}>
          <Copy /> Copy
        </Button>
      }
    >
      <div className="space-y-2">
        <Textarea
          value={text}
          onChange={(e) => setText(e.target.value)}
          spellCheck={false}
          className="num min-h-[360px] text-[12px] leading-5"
        />
        <div className="grid grid-cols-[1fr_2fr_auto] gap-2">
          <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="name" />
          <Input value={notes} onChange={(e) => setNotes(e.target.value)} placeholder="notes" />
          <Button onClick={save} disabled={busy || parseError != null || !name.trim()}>
            <Save /> {name.trim().toLowerCase() === saved.name.toLowerCase() ? "Save" : "Save as new"}
          </Button>
        </div>
        <p className="text-[11px] text-muted-foreground">
          The engine checks the build resolves (weapon, mods, Warframe) before saving.
        </p>
        <ErrorBox error={parseError ? `JSON: ${parseError}` : err} />
      </div>
    </Section>
  );
}

const DEFAULT_SCENARIO = {
  kind: "room",
  level: 100,
  steel_path: false,
  enemies: [{ unit: "Lancer", count: 20 }, { unit: "Heavy Gunner", count: 5 }],
  duration: 120,
  distance: 15,
  spread: 8,
};

function CompareDialog({ open, onOpenChange, names, builds }: {
  open: boolean;
  onOpenChange: (v: boolean) => void;
  names: string[];
  builds: SavedBuild[];
}) {
  const picked = names.map((n) => builds.find((b) => b.name === n)).filter(Boolean) as SavedBuild[];
  const [scenario, setScenario] = useState(JSON.stringify(DEFAULT_SCENARIO, null, 2));
  const [preset, setPreset] = useState("good");
  const [res, setRes] = useState<Json | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const run = async () => {
    setBusy(true);
    setErr(null);
    try {
      setRes(await api.compare(picked.map((b) => b.name), JSON.parse(scenario), preset, 100));
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };
  const rows = Math.max(...picked.map((b) => (b.build.mods ?? []).length), 8);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90vh] overflow-auto sm:max-w-5xl">
        <DialogHeader>
          <DialogTitle>Compare {picked.length} builds</DialogTitle>
          <DialogDescription>Mods side by side; simulate them in one scenario with the same seed.</DialogDescription>
        </DialogHeader>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead className="w-10">Slot</TableHead>
              {picked.map((b) => (
                <TableHead key={b.name}>
                  {b.name}
                  <div className="text-[11px] font-normal text-muted-foreground">{b.weapon}</div>
                </TableHead>
              ))}
            </TableRow>
          </TableHeader>
          <TableBody>
            {Array.from({ length: rows }, (_, i) => (
              <TableRow key={i}>
                <TableCell className="num text-muted-foreground">{i + 1}</TableCell>
                {picked.map((b) => {
                  const m = b.build.mods?.[i];
                  const shared = m && picked.every((o) => (o.build.mods ?? []).some((x: Json) => modName(x) === modName(m)));
                  return (
                    <TableCell key={b.name} className={cn(!shared && m && "text-primary")}>
                      {m ? modName(m) : <span className="text-muted-foreground">—</span>}
                    </TableCell>
                  );
                })}
              </TableRow>
            ))}
            <TableRow>
              <TableCell className="text-[10px] uppercase text-muted-foreground">Arc.</TableCell>
              {picked.map((b) => (
                <TableCell key={b.name}>{(b.build.arcanes ?? []).map(modName).join(", ") || "—"}</TableCell>
              ))}
            </TableRow>
          </TableBody>
        </Table>
        <p className="text-[11px] text-muted-foreground">Highlighted mods are not in every build.</p>
        <div className="grid grid-cols-[1fr_auto] gap-3">
          <Textarea
            value={scenario}
            onChange={(e) => setScenario(e.target.value)}
            spellCheck={false}
            className="num min-h-[150px] text-[12px]"
          />
          <div className="flex w-40 flex-col gap-2">
            <label className="text-[11px] uppercase text-muted-foreground">Player</label>
            <select
              value={preset}
              onChange={(e) => setPreset(e.target.value)}
              className="h-8 rounded-md border bg-background px-2"
            >
              <option value="casual">casual</option>
              <option value="good">good</option>
              <option value="perfect">perfect</option>
            </select>
            <Button onClick={run} disabled={busy || picked.length < 2}>
              {busy ? "Simulating…" : "Simulate"}
            </Button>
          </div>
        </div>
        <ErrorBox error={err} />
        {res && (
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Build</TableHead>
                <TableHead className="text-right">{objectiveLabel(res.builds?.[0]?.objective)}</TableHead>
                <TableHead className="text-right">vs best</TableHead>
                <TableHead className="text-right">Sust. DPS</TableHead>
                <TableHead className="text-right">Cleared</TableHead>
                <TableHead className="text-right">Survival</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {(res.builds ?? []).map((r: Json) => (
                <TableRow key={r.build}>
                  <TableCell>{r.label}</TableCell>
                  <TableCell className="num text-right">
                    {objectiveValue(r.objective, r.median)}{" "}
                    <span className="text-muted-foreground">
                      ({objectiveValue(r.objective, r.p10)}–{objectiveValue(r.objective, r.p90)})
                    </span>
                  </TableCell>
                  <TableCell className="num text-right">{pct(r.relative_to_best)}</TableCell>
                  <TableCell className="num text-right">{num(r.sustained_dps)}</TableCell>
                  <TableCell className="num text-right">{pct(r.cleared_share)}</TableCell>
                  <TableCell className="num text-right">
                    {r.survival_chance == null ? "—" : pct(r.survival_chance)}
                    {r.time_to_death != null && <span className="text-muted-foreground"> · {secs(r.time_to_death)}</span>}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </DialogContent>
    </Dialog>
  );
}
