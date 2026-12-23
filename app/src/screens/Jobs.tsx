// Jobs Claude started (optimizer searches): live progress, partial results
// while running, the ranked builds when done.
import { useEffect, useState } from "react";
import { api, usePoll, type Json, type JobRow } from "@/lib/api";
import { useNav } from "@/lib/nav";
import { Bar, Empty, ErrorBox, JobBadge, PageHeader, Section, Stat, Tag } from "@/components/bits";
import { AuditReport } from "@/components/synergy";
import { Thumb } from "@/components/mods";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Progress } from "@/components/ui/progress";
import { Button } from "@/components/ui/button";
import { modName, num, objectiveLabel, objectiveValue, pct, secs, when } from "@/lib/format";
import { cn } from "@/lib/utils";
import { toast } from "sonner";

export function Jobs() {
  const { route, go } = useNav();
  const list = usePoll(() => api.jobs(200), 1500);
  const jobs = list.data ?? [];
  const selected = typeof route.id === "number" ? route.id : jobs[0]?.id;
  const running = jobs.filter((j) => j.status === "running" || j.status === "queued").length;

  return (
    <div className="flex h-full flex-col">
      <PageHeader title="Jobs">
        <span className="text-muted-foreground">
          {running > 0 ? `${running} running` : "Claude starts searches through MCP (optimize)"}
        </span>
      </PageHeader>
      <div className="grid min-h-0 flex-1 grid-cols-[420px_1fr]">
        <ScrollArea className="border-r border-sidebar-border bg-[#0c0f14]">
          <ErrorBox error={list.error} />
          {jobs.length === 0 && !list.loading ? (
            <Empty>No dummies have been harmed yet. Ask Claude to optimize a build.</Empty>
          ) : (
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead className="w-12">#</TableHead>
                  <TableHead>Subject</TableHead>
                  <TableHead className="w-24">Status</TableHead>
                  <TableHead className="w-28">Progress</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {jobs.map((j) => (
                  <JobLine key={j.id} j={j} active={j.id === selected} onClick={() => go({ screen: "jobs", id: j.id })} />
                ))}
              </TableBody>
            </Table>
          )}
        </ScrollArea>
        <div className="min-h-0">{selected != null ? <JobDetail id={selected} /> : <Empty>Select a job</Empty>}</div>
      </div>
    </div>
  );
}

function JobLine({ j, active, onClick }: { j: JobRow; active: boolean; onClick: () => void }) {
  return (
    <TableRow onClick={onClick} className={cn("cursor-pointer border-l-2", active ? "border-l-primary bg-card" : "border-l-transparent")}>
      <TableCell className="num text-muted-foreground">{j.id}</TableCell>
      <TableCell>
        <div className={cn("truncate font-medium", active ? "text-heading" : "text-[#c9ced8]")}>{j.subject ?? j.kind}</div>
        <div className="text-[11px] text-muted-foreground">
          {j.kind} · {when(j.created_at)}
        </div>
      </TableCell>
      <TableCell>
        <JobBadge status={j.status} />
      </TableCell>
      <TableCell>
        <Bar value={j.progress} />
        <div className="mt-1 truncate text-[11px] text-muted-foreground">{j.stage ?? ""}</div>
      </TableCell>
    </TableRow>
  );
}

function JobDetail({ id }: { id: number }) {
  // Poll fast while it runs; once finished, the result doesn't change.
  const [live, setLive] = useState(true);
  const job = usePoll(() => api.job(id), live ? 1000 : 0, id);
  const j = job.data;
  useEffect(() => setLive(true), [id]);
  useEffect(() => {
    if (j && ["done", "failed", "cancelled", "interrupted"].includes(j.status)) setLive(false);
  }, [j]);
  if (job.error) return <ErrorBox error={job.error} />;
  if (!j) return null;
  const req = j.input ?? {};
  const sum = j.summary;
  return (
    <ScrollArea className="h-full">
      <div className="space-y-4 px-7 py-5">
        <div className="flex flex-wrap items-center gap-3 border-b border-sidebar-border pb-4">
          <Thumb name={req.weapon ?? req.build?.weapon} contain className="size-14" />
          <div className="flex flex-col gap-1">
            <span className="cap text-[12px] font-semibold text-primary">Job #{j.id} · {j.kind}</span>
            <h2 className="cap text-[28px] leading-none font-bold text-heading">{req.weapon ?? req.build?.weapon ?? j.kind}</h2>
          </div>
          <JobBadge status={j.status} />
          <span className="ml-auto text-[12px] text-muted-foreground">
            started {when(j.started_at)} {j.finished_at && `· finished ${when(j.finished_at)}`}
          </span>
        </div>
        {!["done", "failed", "cancelled", "interrupted"].includes(j.status) && (
          <div className="space-y-1">
            <Progress value={j.progress * 100} />
            <div className="text-[12px] text-muted-foreground">
              {j.stage ?? "queued"} · {pct(j.progress)}
            </div>
          </div>
        )}
        {j.status === "failed" ? (
          <ErrorBox error={j.error} />
        ) : (
          j.error && j.error !== j.status && <p className="text-muted-foreground">{j.error}</p>
        )}
        <Section title="Request">
          <Request req={req} />
        </Section>
        {j.kind === "audit" && j.result ? (
          <AuditReport r={j.result} />
        ) : sum ? (
          <Ranked sum={sum} />
        ) : j.partial ? (
          <Partial partial={j.partial} />
        ) : null}
      </div>
    </ScrollArea>
  );
}

function Request({ req }: { req: Json }) {
  const sc = req.scenario ?? {};
  const enemies = (sc.enemies ?? []).map((e: Json) => `${e.count ?? 1}× ${e.unit}`).join(", ");
  return (
    <div className="grid grid-cols-4 gap-2">
      <Stat label="Weapon" value={<span className="font-sans text-[14px]">{req.weapon ?? req.build?.weapon ?? "—"}</span>} />
      <Stat
        label="Scenario"
        value={<span className="font-sans text-[14px]">{sc.kind ?? "—"}</span>}
        sub={`level ${sc.level ?? "?"}${sc.steel_path ? " SP" : ""} · ${enemies}`}
      />
      <Stat label="Objective" value={<span className="font-sans text-[14px]">{objectiveLabel(req.objective) || "default"}</span>} />
      <Stat
        label="Survival filter"
        value={req.min_survival === null ? "off" : pct(req.min_survival ?? 0.95)}
        sub={req.build?.frame ? req.build.frame.warframe : "no Warframe: not used"}
      />
    </div>
  );
}

/** While searching: the best mod sets so far. */
function Partial({ partial }: { partial: Json }) {
  if (!Array.isArray(partial)) {
    return (
      <Section title="So far">
        <div className="num grid grid-cols-4 gap-2">
          {Object.entries(partial).map(([k, v]) => (
            <Stat key={k} label={k} value={typeof v === "number" ? num(v) : String(v)} />
          ))}
        </div>
      </Section>
    );
  }
  return (
    <Section title={`Best so far (${partial.length})`}>
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead className="w-10">#</TableHead>
            <TableHead>Mods</TableHead>
            <TableHead className="w-28 text-right">Screen value</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {partial.slice(0, 25).map((p: Json, i: number) => (
            <TableRow key={i}>
              <TableCell className="num text-muted-foreground">{i + 1}</TableCell>
              <TableCell className="whitespace-normal">{(p.mods ?? []).map(modName).join(" · ")}</TableCell>
              <TableCell className="num text-right">{num(p.value)}</TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </Section>
  );
}

/** Done: the ranked builds with their simulated numbers. */
function Ranked({ sum }: { sum: Json }) {
  const { go } = useNav();
  const builds: Json[] = sum.builds ?? [];
  const obj = sum.objective;
  const save = async (b: Json) => {
    const name = window.prompt("Save this build as", `${sum.weapon} #${b.rank}`);
    if (!name) return;
    try {
      await api.saveBuild(name, b.build, `optimizer rank ${b.rank}`);
      toast.success(`Saved "${name}"`);
      go({ screen: "builds", id: name });
    } catch (e) {
      toast.error(String(e));
    }
  };
  return (
    <>
      <Section title={`Ranked builds · ${objectiveLabel(obj)}`} right={<SearchStats s={sum.search} />}>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead className="w-10">#</TableHead>
              <TableHead>Mods</TableHead>
              <TableHead className="w-32 text-right">{objectiveLabel(obj)}</TableHead>
              <TableHead className="w-24 text-right">Sust. DPS</TableHead>
              <TableHead className="w-20 text-right">Survival</TableHead>
              <TableHead className="w-16" />
            </TableRow>
          </TableHeader>
          <TableBody>
            {builds.map((b) => (
              <TableRow key={b.rank}>
                <TableCell className="num text-muted-foreground">{b.rank}</TableCell>
                <TableCell className="whitespace-normal">
                  <div className="mb-1.5 flex gap-1">
                    {(b.build?.mods ?? []).map((m: Json, i: number) => (
                      <span key={i} title={modName(m)}>
                        <Thumb name={modName(m)} className="size-8" />
                      </span>
                    ))}
                    {(b.build?.arcanes ?? []).map((m: Json, i: number) => (
                      <span key={`a${i}`} title={modName(m)} className="ml-1.5">
                        <Thumb name={modName(m)} contain frame="#d9b26a" className="size-8" />
                      </span>
                    ))}
                  </div>
                  <div className="text-[12px] text-[#c9ced8]">{(b.build?.mods ?? []).map(modName).join(" · ")}</div>
                  <FrameLine b={b} />
                  <LevelsLine obj={obj} levels={b.levels} />
                  {(b.elements?.length > 0 || b.build?.arcanes?.length > 0) && (
                    <div className="text-[11px] text-muted-foreground">
                      {b.elements?.join(" + ")}
                      {b.build?.arcanes?.length > 0 && ` · ${b.build.arcanes.map(modName).join(", ")}`}
                    </div>
                  )}
                </TableCell>
                <TableCell className="num text-right">
                  {objectiveValue(obj, b.value)}
                  {b.range && (
                    <div className="text-[11px] text-muted-foreground">
                      {objectiveValue(obj, b.range[0])}–{objectiveValue(obj, b.range[1])}
                    </div>
                  )}
                </TableCell>
                <TableCell className="num text-right">{num(b.summary?.sustained_dps)}</TableCell>
                <TableCell className="num text-right">
                  {(b.summary?.survival_chance ?? b.survival_chance) == null
                    ? "—"
                    : pct(b.summary?.survival_chance ?? b.survival_chance)}
                  {b.summary?.time_to_death != null && (
                    <div className="text-[11px] text-muted-foreground">dies {secs(b.summary.time_to_death)}</div>
                  )}
                </TableCell>
                <TableCell>
                  <Button size="sm" variant="ghost" onClick={() => save(b)}>
                    Save
                  </Button>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Section>
      {sum.frame_search && <FrameSearchReport obj={obj} f={sum.frame_search} />}
      {(sum.notes?.length > 0 || sum.assumed?.length > 0) && (
        <Section title="Notes">
          <ul className="list-disc space-y-1 pl-4 text-muted-foreground">
            {(sum.notes ?? []).map((n: string, i: number) => (
              <li key={i}>{n}</li>
            ))}
          </ul>
          {sum.assumed?.length > 0 && (
            <div className="mt-3 flex flex-wrap gap-1.5">
              {sum.assumed.map((a: string) => (
                <button key={a} className="cursor-pointer" onClick={() => go({ screen: "mechanics", id: a })}>
                  <Tag tone="assumed" className="normal-case">
                    {a}
                  </Tag>
                </button>
              ))}
            </div>
          )}
        </Section>
      )}
    </>
  );
}

function SearchStats({ s }: { s?: Json }) {
  if (!s) return null;
  return (
    <span className="num text-[11px] text-muted-foreground">
      {s.screened} screened · {s.simulated} simulated × {s.runs_each} · {num(s.seconds)} s
    </span>
  );
}

/** A loadout's Warframe setup and companion, in one line. */
function FrameLine({ b }: { b: Json }) {
  const f = b.build?.frame;
  const pet = b.build?.companion?.name;
  if (!f && !pet) return null;
  const parts: string[] = [];
  if (f) {
    parts.push(f.warframe);
    if (f.helminth) parts.push(`${f.helminth.ability} for ${f.helminth.replaces}`);
    if (f.mods?.length) parts.push(f.mods.map(modName).join(", "));
    if (f.arcanes?.length) parts.push(f.arcanes.map(modName).join(", "));
    if (f.shards?.length) parts.push(`shards: ${f.shards.join(", ")}`);
  }
  if (pet) parts.push(pet);
  return <div className="mt-1 text-[11px] text-muted-foreground">{parts.join(" · ")}</div>;
}

/** The objective and survival at each level (loadouts ranked across levels). */
function LevelsLine({ obj, levels }: { obj: string; levels?: Json[] }) {
  if (!levels?.length) return null;
  return (
    <div className="mt-1 flex flex-wrap gap-x-3 text-[11px]">
      {levels.map((l) => (
        <span key={l.level} className="num">
          <span className="text-muted-foreground">L{l.level}</span> {objectiveValue(obj, l.value)}
          {l.survival_chance != null && (
            <span className={l.survival_chance < 0.95 ? "text-destructive" : "text-muted-foreground"}>
              {" "}
              {pct(l.survival_chance)}
            </span>
          )}
        </span>
      ))}
    </div>
  );
}

/** What the Warframe search added, how the Helminth choices ranked, capacity. */
function FrameSearchReport({ obj, f }: { obj: string; f: Json }) {
  const fit = f.fit;
  return (
    <Section
      title="Warframe search"
      right={
        <span className="num text-[11px] text-muted-foreground">
          {f.simulations} simulations · {f.stopped}
        </span>
      }
    >
      <div className="space-y-3">
        <ol className="list-decimal space-y-0.5 pl-5 text-[12px] text-[#c9ced8]">
          {(f.added ?? []).map((a: string, i: number) => (
            <li key={i}>{a}</li>
          ))}
        </ol>
        {fit && (
          <div className="num text-[12px] text-muted-foreground">
            capacity {fit.drain} of {fit.capacity} (aura +{fit.aura_capacity}) · {fit.forma} Forma
            {fit.exilus && ` · Exilus: ${fit.exilus}`}
          </div>
        )}
        {f.helminth_ranking?.length > 0 && (
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Helminth</TableHead>
                <TableHead className="w-32 text-right">{objectiveLabel(obj)}</TableHead>
                <TableHead className="w-24 text-right">Survival</TableHead>
                <TableHead className="w-28 text-right">Tried with</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {f.helminth_ranking.slice(0, 8).map((h: Json) => (
                <TableRow key={h.choice}>
                  <TableCell>{h.choice}</TableCell>
                  <TableCell className="num text-right">{objectiveValue(obj, h.value)}</TableCell>
                  <TableCell className="num text-right">
                    {h.survival_chance == null ? "—" : pct(h.survival_chance)}
                  </TableCell>
                  <TableCell className="text-right text-[11px] text-muted-foreground">
                    {h.final_mods ? "final mods" : "given mods"}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
        {f.not_compared?.length > 0 && (
          <p className="text-[11px] text-muted-foreground">
            Not compared (no script): {f.not_compared.join(", ")}
          </p>
        )}
      </div>
    </Section>
  );
}
