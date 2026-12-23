// Saved builds: the mod board (cards with wiki art, capacity and Forma),
// what one hit does, the Warframe's stats and casts, an editor, and
// side-by-side comparison.
import { useEffect, useMemo, useState } from "react";
import { Copy, GitCompare, Pencil, Plus, Save, Star, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { api, useArt, usePoll, type Json, type SavedBuild } from "@/lib/api";
import { useNav } from "@/lib/nav";
import { ConfidenceBadge, DamageBar, Empty, ErrorBox, Figure, PageHeader, Section, Stat, Tag } from "@/components/bits";
import { ArcaneCard, EmptySlot, ModCard, Pips, Polarity, Thumb, rarity } from "@/components/mods";
import { Synergies } from "@/components/synergy";
import { NewBuildDialog } from "@/components/newBuild";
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
  const [creating, setCreating] = useState(false);
  const toggle = (n: string) => setPicked((p) => (p.includes(n) ? p.filter((x) => x !== n) : [...p, n]));
  const star = async (b: SavedBuild) => {
    try {
      await api.favoriteBuild(b.name, !b.favorite);
      list.reload();
    } catch (e) {
      toast.error(String(e));
    }
  };

  return (
    <div className="flex h-full flex-col">
      <PageHeader title="Builds">
        <Button size="sm" onClick={() => setCreating(true)}>
          <Plus /> New build
        </Button>
        <Button size="sm" variant="outline" disabled={picked.length < 2} onClick={() => setComparing(true)}>
          <GitCompare /> Compare {picked.length > 0 && `(${picked.length})`}
        </Button>
      </PageHeader>
      <div className="grid min-h-0 flex-1 grid-cols-[260px_1fr]">
        <ScrollArea className="border-r border-sidebar-border bg-[#0c0f14]">
          <ErrorBox error={list.error} />
          {builds.length === 0 && !list.loading && (
            <Empty>No saved builds. Press New build for a prompt to give Claude; it saves them with save_build.</Empty>
          )}
          <ul className="flex flex-col gap-0.5 p-2">
            {builds.map((b) => {
              const on = b.name === current?.name;
              return (
                <li
                  key={b.name}
                  onClick={() => go({ screen: "builds", id: b.name })}
                  className={cn(
                    "chs flex cursor-pointer items-center gap-2.5 border-l-2 px-2.5 py-2",
                    on ? "border-primary bg-card" : "border-transparent hover:bg-card/60",
                  )}
                >
                  <input
                    type="checkbox"
                    className="accent-[var(--primary)]"
                    checked={picked.includes(b.name)}
                    onClick={(e) => e.stopPropagation()}
                    onChange={() => toggle(b.name)}
                    aria-label={`Pick ${b.name} for comparison`}
                    title="Pick for comparison"
                  />
                  <Thumb name={b.weapon} contain className="size-9" />
                  <div className="min-w-0 flex-1">
                    <div className={cn("truncate text-[13px] font-medium", on ? "text-heading" : "text-[#c9ced8]")}>
                      {b.name}
                    </div>
                    <div className="truncate text-[11px] text-muted-foreground">
                      {b.weapon}
                      {b.build?.frame?.warframe && ` · ${b.build.frame.warframe}`} · {when(b.updated_at)}
                    </div>
                  </div>
                  <button
                    className={cn(
                      "cursor-pointer p-1",
                      b.favorite ? "text-primary" : "text-muted-foreground/40 hover:text-muted-foreground",
                    )}
                    onClick={(e) => {
                      e.stopPropagation();
                      star(b);
                    }}
                    aria-label={b.favorite ? `Unfavourite ${b.name}` : `Favourite ${b.name}`}
                    title={b.favorite ? "Favourite (listed first)" : "Favourite"}
                  >
                    <Star className="size-4" fill={b.favorite ? "currentColor" : "none"} />
                  </button>
                </li>
              );
            })}
          </ul>
        </ScrollArea>
        <div className="min-h-0">
          {current ? (
            <BuildDetail
              key={current.name}
              saved={current}
              onSaved={list.reload}
              onGone={(next) => {
                setPicked((p) => p.filter((x) => x !== current.name));
                list.reload();
                go({ screen: "builds", id: next });
              }}
            />
          ) : (
            <Empty>Select a build</Empty>
          )}
        </div>
      </div>
      <CompareDialog open={comparing} onOpenChange={setComparing} names={picked} builds={builds} />
      <NewBuildDialog open={creating} onOpenChange={setCreating} />
    </div>
  );
}

function BuildDetail({
  saved,
  onSaved,
  onGone,
}: {
  saved: SavedBuild;
  onSaved: () => void;
  /** After a rename (the new name) or a delete (undefined). */
  onGone: (next?: string) => void;
}) {
  const rename = async () => {
    const to = window.prompt("Rename build", saved.name)?.trim();
    if (!to || to === saved.name) return;
    try {
      const r = await api.renameBuild(saved.name, to);
      toast.success(`Renamed to "${r.renamed}"`);
      onGone(r.renamed);
    } catch (e) {
      toast.error(String(e));
    }
  };
  const remove = async () => {
    if (!window.confirm(`Delete "${saved.name}"? This can't be undone.`)) return;
    try {
      await api.deleteBuild(saved.name);
      toast.success(`Deleted "${saved.name}"`);
      onGone(undefined);
    } catch (e) {
      toast.error(String(e));
    }
  };
  const detail = usePoll(() => api.buildDetail(saved.build), 0, saved.updated_at);
  const board = usePoll(() => api.modBoard(saved.build), 0, saved.updated_at);
  const syn = usePoll(() => api.synergies(saved.name, saved.build), 0, saved.updated_at);
  const d = detail.data;
  const b = d?.build ?? saved.build;
  const art = useArt(b.weapon);
  return (
    <ScrollArea className="h-full">
      <header className="flex flex-wrap items-center gap-5 border-b border-sidebar-border bg-sidebar px-7 py-5">
        <div className="ch flex size-[84px] shrink-0 items-center justify-center bg-secondary">
          {art && <img src={art} alt="" className="size-[76px] object-contain" />}
        </div>
        <div className="flex min-w-[280px] flex-1 flex-col gap-1.5">
          <div className="flex flex-wrap items-center gap-2.5">
            <h2 className="cap text-[30px] leading-none font-bold text-heading">{saved.name}</h2>
            <ConfidenceBadge level={d?.hit?.confidence?.level} />
            <div className="ml-auto flex gap-1">
              <Button size="sm" variant="ghost" onClick={rename}>
                <Pencil /> Rename
              </Button>
              <Button size="sm" variant="ghost" className="text-destructive hover:text-destructive" onClick={remove}>
                <Trash2 /> Delete
              </Button>
            </div>
          </div>
          <span className="text-[13px] text-muted-foreground">
            {b.weapon}
            {b.incarnon ? " (Incarnon)" : ""}
            {b.attack ? ` · ${b.attack}` : ""}
            {b.frame?.warframe ? ` · ${b.frame.warframe}` : ""}
            {b.companion?.name ? ` · ${b.companion.name}` : ""}
            {b.ability_strength ? ` · strength ${pct(b.ability_strength)}` : ""}
          </span>
          {(b.buffs?.length ?? 0) > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {b.buffs.map((x: Json, i: number) => (
                <span key={i} className="chs bg-secondary px-2 py-0.5 text-[11px] text-[#c9ced8]">
                  {x.label ?? `${x.kind} ${num(x.value)}`}
                  {/assum/i.test(x.label ?? "") && <span className="text-[#f2b56a]"> · assumed</span>}
                </span>
              ))}
            </div>
          )}
          {saved.notes && <p className="text-[12px] text-muted-foreground">{saved.notes}</p>}
        </div>
      </header>
      <div className="px-7 pt-4 pb-10">
        <ErrorBox error={detail.error ?? board.error} />
        <Tabs defaultValue="board">
          <TabsList variant="line" className="mb-4">
            <TabsTrigger value="board">Mod board</TabsTrigger>
            {b.frame && <TabsTrigger value="frame">Warframe</TabsTrigger>}
            {b.companion && <TabsTrigger value="companion">Companion</TabsTrigger>}
            {b.loadout && <TabsTrigger value="loadout">Loadout</TabsTrigger>}
            <TabsTrigger value="synergies">Synergies</TabsTrigger>
            <TabsTrigger value="edit">Edit JSON</TabsTrigger>
          </TabsList>
          <TabsContent value="board">
            <WeaponBoard board={board.data} hit={d?.hit} />
          </TabsContent>
          {b.frame && (
            <TabsContent value="frame" className="space-y-4">
              <FrameBoard board={board.data?.frame} />
              {d?.frame && !d.frame.error && <Frame f={d.frame} surv={d.survival} build={b} />}
              {d?.frame?.error && <ErrorBox error={d.frame.error} />}
            </TabsContent>
          )}
          {b.companion && (
            <TabsContent value="companion" className="space-y-4">
              <CompanionBoard board={board.data?.companion} stats={d?.companion} />
            </TabsContent>
          )}
          {b.loadout && (
            <TabsContent value="loadout" className="space-y-6">
              <p className="text-[12px] text-muted-foreground">
                Carried, not fired: {b.weapon} fires. These count through effects that read them (Hunter Synergy
                reads the primary).
              </p>
              {(["primary", "secondary", "melee"] as const).map((slot) =>
                board.data?.loadout?.[slot] ? (
                  <div key={slot} className="space-y-2">
                    <h3 className="cap text-[13px] font-semibold text-heading">
                      {slot} · {d?.loadout?.[slot]?.build?.weapon ?? b.loadout[slot]?.weapon}
                    </h3>
                    <WeaponBoard board={board.data.loadout[slot]} hit={d?.loadout?.[slot]?.hit} />
                  </div>
                ) : null,
              )}
            </TabsContent>
          )}
          <TabsContent value="synergies">
            <ErrorBox error={syn.error} />
            <Synergies data={syn.data} />
          </TabsContent>
          <TabsContent value="edit">
            <Editor saved={saved} onSaved={onSaved} />
          </TabsContent>
        </Tabs>
      </div>
    </ScrollArea>
  );
}

/** Drain in a slot (`capacity.polarity`): half when matched, +25% when not. */
function slotDrain(drain: number, mod?: string, slot?: string | null) {
  if (!slot || !mod || mod === "Universal") return drain;
  return mod === slot ? Math.ceil(drain / 2) : Math.ceil((5 * drain) / 4);
}

function WeaponBoard({ board, hit }: { board: Json; hit: Json }) {
  const [sel, setSel] = useState(0);
  if (!board) return <div className="h-[600px]" />;
  const mods: Json[] = board.mods ?? [];
  const fit = board.fit;
  const n = Math.max(board.slots ?? 8, mods.length);
  const used = fit?.drain;
  const chosen = mods[sel] ?? mods[0];
  return (
    <div className="flex flex-wrap gap-6">
      <section className="flex min-w-0 flex-[999_1_640px] flex-col gap-4">
        <div className="flex items-center gap-4">
          <span className="cap text-[13px] font-semibold text-muted-foreground">Capacity</span>
          <div className="relative h-2 flex-1 bg-secondary">
            {used != null && (
              <div className="absolute inset-y-0 left-0 bg-primary" style={{ width: `${(100 * used) / board.capacity}%` }} />
            )}
          </div>
          {fit ? (
            <>
              <span className="num text-[14px] text-heading">
                {used}
                <span className="text-muted-foreground"> / {board.capacity}</span>
              </span>
              <span className="num text-[12px] text-muted-foreground">
                {fit.forma} Forma{fit.forma === 1 ? "" : "s"}
              </span>
            </>
          ) : (
            <Tag tone="bad">does not fit in {board.capacity}</Tag>
          )}
        </div>
        {(board.arcanes?.length ?? 0) > 0 && (
          <div className="flex flex-wrap gap-3">
            {board.arcanes.map((a: Json, i: number) => (
              <ArcaneCard key={i} c={a} />
            ))}
          </div>
        )}
        <div className="grid grid-cols-4 gap-3">
          {Array.from({ length: n }, (_, i) => {
            const m = mods[i];
            if (!m) return <EmptySlot key={i} />;
            const slot = fit?.slots?.[i] ?? null;
            const formaed = fit?.formaed?.[i];
            return (
              <div key={i} className="flex flex-col gap-1.5">
                <ModCard c={m} drain={slotDrain(m.drain, m.polarity, slot)} selected={i === sel} onClick={() => setSel(i)} />
                <span className="num flex items-center gap-1 pl-1 text-[11px] text-faint">
                  {slot ? (
                    <>
                      <Polarity p={slot} /> {slot} slot · {formaed ? "forma" : "innate"}
                    </>
                  ) : (
                    "no polarity"
                  )}
                </span>
              </div>
            );
          })}
        </div>
        <p className="text-[11px] text-faint">
          Slots follow the fewest Forma that fit {board.capacity} capacity with the weapon&apos;s own polarities
          {board.innate?.length ? ` (${board.innate.join(", ")})` : ""}, as the optimizer places them. Art from the wiki.
        </p>
      </section>
      <aside className="grid min-w-0 flex-[1_1_300px] grid-cols-[repeat(auto-fit,minmax(300px,1fr))] content-start gap-4">
        {chosen && !chosen.missing && <ModDetail c={chosen} slot={fit?.slots?.[sel]} formaed={fit?.formaed?.[sel]} />}
        {hit && !hit.error && <Hit hit={hit} />}
        {hit?.error && <ErrorBox error={hit.error} />}
      </aside>
    </div>
  );
}

function ModDetail({ c, slot, formaed }: { c: Json; slot?: string | null; formaed?: boolean }) {
  const art = useArt(c.name);
  const r = rarity(c.rarity);
  return (
    <div className="ch flex flex-col bg-card">
      <div className="relative h-[150px] overflow-hidden bg-secondary">
        {art && <img src={art} alt="" className="size-full object-cover" />}
        <div className="absolute inset-0 bg-gradient-to-b from-transparent from-30% to-card" />
      </div>
      <div className="flex flex-col gap-2.5 px-[18px] pb-[18px]">
        <span className="cap flex items-center gap-1.5 text-[11px]" style={{ color: r.frame }}>
          {r.label} · <Polarity p={c.polarity} /> {c.polarity}
        </span>
        <span className="cap text-[24px] leading-none font-bold text-heading">{c.name}</span>
        <span className="text-[14px] leading-normal whitespace-pre-line text-[#e6e8ee]">{c.text}</span>
        <Pips rank={c.rank} max={c.max_rank} color={r.frame} />
        <div className="grid grid-cols-3 gap-2 border-t border-border pt-2.5">
          <Figure label="Rank" value={`${c.rank} / ${c.max_rank}`} />
          <Figure
            label="Drain"
            value={
              <>
                {slotDrain(c.drain, c.polarity, slot)} <span className="text-faint">/ {c.drain}</span>
              </>
            }
          />
          <Figure label="Slot" value={slot ? (formaed ? "forma" : "innate") : "none"} />
        </div>
        {c.set?.bonus?.length > 0 && (
          <div className="flex flex-col gap-1 border-t border-border pt-2.5 text-[12px] text-muted-foreground">
            <span className="cap text-[11px] text-faint">Set bonus</span>
            {c.set.bonus.map((x: string, i: number) => (
              <span key={i}>
                {i + 1}: {x}
              </span>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

function FrameBoard({ board }: { board: Json }) {
  if (!board) return null;
  const mods: Json[] = board.mods ?? [];
  return (
    <div className="flex flex-col gap-4">
      {(board.arcanes?.length ?? 0) > 0 && (
        <div className="flex flex-wrap gap-3">
          {board.arcanes.map((a: Json, i: number) => (
            <ArcaneCard key={i} c={a} />
          ))}
        </div>
      )}
      <div className="grid grid-cols-5 gap-3">
        {Array.from({ length: Math.max(10, mods.length) }, (_, i) =>
          mods[i] ? <ModCard key={i} c={mods[i]} /> : <EmptySlot key={i} />,
        )}
      </div>
    </div>
  );
}

function CompanionBoard({ board, stats }: { board: Json; stats: Json }) {
  if (!board) return null;
  const mods: Json[] = board.mods ?? [];
  const precepts: Json[] = board.precepts ?? [];
  const c = stats?.companion;
  const h = stats?.hit ?? {};
  return (
    <div className="flex flex-col gap-4">
      {stats?.error && <ErrorBox error={stats.error} />}
      {c && (
        <Section title={`${c.name} · ${c.kind}${stats.weapon ? ` · ${stats.weapon}` : ""}`}>
          <div className="grid grid-cols-6 gap-x-2 gap-y-3">
            <Figure label="Health" value={num(c.health)} />
            <Figure label="Shields" value={num(c.shield)} />
            <Figure label="Armor" value={num(c.armor)} />
            <Figure label="Crit" value={pct(h.crit_chance)} sub={`×${num(h.crit_multiplier)}`} />
            <Figure label="Status" value={pct(h.status_chance)} sub={`arsenal ${num(h.arsenal)}`} />
            <Figure
              label="Per attack"
              value={num(h.per_shot)}
              sub={`${num(h.fire_rate)}/s × ${pct(stats.attack_share)} attacking`}
              tone="text-primary"
            />
          </div>
        </Section>
      )}
      <div className="grid grid-cols-5 gap-3">
        {Array.from({ length: Math.max(5, mods.length) }, (_, i) =>
          mods[i] ? <ModCard key={i} c={mods[i]} /> : <EmptySlot key={i} />,
        )}
      </div>
      {precepts.length > 0 && (
        <div className="grid grid-cols-5 gap-3">
          {precepts.map((p, i) => (
            <ModCard key={i} c={p} />
          ))}
        </div>
      )}
      {(stats?.precepts?.length ?? 0) > 0 && (
        <ul className="flex flex-col gap-1 text-[12px] text-muted-foreground">
          {stats.precepts.map((p: Json, i: number) => (
            <li key={i}>
              {p.name}: {p.simulated ? <Tag tone="measured">simulated</Tag> : <Tag tone="assumed">not simulated</Tag>}
            </li>
          ))}
        </ul>
      )}
      {(stats?.assumed?.length ?? 0) > 0 && (
        <p className="text-[11px] text-muted-foreground">Assumed: {stats.assumed.join(", ")}</p>
      )}
    </div>
  );
}

function Hit({ hit }: { hit: Json }) {
  const m = hit.modded ?? {};
  const t = m.timing ?? {};
  const e = hit.expected ?? {};
  return (
    <Section title={`One hit · ${hit.attack}`}>
      <div className="flex flex-col gap-3.5">
        <div className="grid grid-cols-3 gap-x-2 gap-y-3">
          <Figure label="Per pellet" value={num(m.total_per_pellet)} sub={`arsenal ${num(m.arsenal_total)}`} />
          <Figure label="Multishot" value={num(m.multishot)} />
          <Figure label="Fire rate" value={num(t.fire_rate)} sub={`mag ${num(t.magazine)} · ${num(t.reload)} s`} />
          <Figure label="Crit" value={pct(m.crit_chance)} sub={`×${num(m.crit_multiplier)}`} />
          <Figure label="Status" value={pct(m.status_chance)} sub={`dmg +${pct(m.status_damage)}`} />
          <Figure label="Per shot" value={num(e.total_health_per_shot)} sub="to health" tone="text-primary" />
        </div>
        {m.damage_per_pellet && <DamageBar parts={m.damage_per_pellet} />}
        {m.elements_formed?.length > 0 && (
          <span className="text-[11px] text-muted-foreground">formed: {m.elements_formed.join(", ")}</span>
        )}
        {hit.notes?.length > 0 && (
          <ul className="flex flex-col gap-1 border-t border-border pt-2.5 text-[12px] leading-normal text-muted-foreground">
            {hit.notes.map((n: string, i: number) => (
              <li key={i}>{n}</li>
            ))}
          </ul>
        )}
      </div>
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
