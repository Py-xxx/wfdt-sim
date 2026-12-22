// Simulacrum tests: the recipe, what each reading predicts, a form for what
// was seen, and the verdict that settles (or contradicts) a rule.
import { useMemo, useState } from "react";
import { FlaskConical } from "lucide-react";
import { api, usePoll, type Json } from "@/lib/api";
import { useNav } from "@/lib/nav";
import { Empty, ErrorBox, PageHeader, RuleBadge, Section, Tag } from "@/components/bits";
import { ListItem, Row } from "@/components/kit";
import { OutcomeTag } from "@/screens/Mechanics";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Input } from "@/components/ui/input";
import { Button } from "@/components/ui/button";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { modName, num, when } from "@/lib/format";
import { cn } from "@/lib/utils";
import { toast } from "sonner";

export function Tests() {
  const { route, go } = useNav();
  const list = usePoll(api.tests, 0);
  const tests: Json[] = list.data?.tests ?? [];
  const [filter, setFilter] = useState<"all" | "planned" | "recorded">("all");
  const [planning, setPlanning] = useState(false);
  const shown = tests.filter((t) => filter === "all" || t.status === filter);
  const selected = typeof route.id === "number" ? route.id : shown[0]?.test;
  const planned = tests.filter((t) => t.status === "planned").length;

  return (
    <div className="flex h-full flex-col">
      <PageHeader title="Tests">
        <span className="text-muted-foreground">
          {planned} waiting for the Simulacrum · {tests.length - planned} recorded
        </span>
        <Button size="sm" onClick={() => setPlanning(true)}>
          <FlaskConical className="size-3.5" /> Plan a test
        </Button>
      </PageHeader>
      <div className="grid min-h-0 flex-1 grid-cols-[380px_1fr]">
        <div className="flex min-h-0 flex-col border-r border-sidebar-border bg-[#0c0f14]">
          <div className="border-b border-sidebar-border px-3 pt-1">
            <Tabs value={filter} onValueChange={(v) => setFilter(v as typeof filter)}>
              <TabsList variant="line">
                <TabsTrigger value="all">All</TabsTrigger>
                <TabsTrigger value="planned">Planned</TabsTrigger>
                <TabsTrigger value="recorded">Recorded</TabsTrigger>
              </TabsList>
            </Tabs>
          </div>
          <ScrollArea className="min-h-0 flex-1">
            <ErrorBox error={list.error} />
            {shown.map((t) => (
              <ListItem key={t.test} active={t.test === selected} onClick={() => go({ screen: "tests", id: t.test })}>
                <div className="flex items-center gap-2">
                  <span className="num text-[11px] text-faint">#{t.test}</span>
                  <span className="num min-w-0 flex-1 truncate text-[12.5px] text-heading">{t.subject}</span>
                  {t.outcome ? <OutcomeTag outcome={t.outcome} /> : <Tag tone="brass">planned</Tag>}
                </div>
                <div className="flex gap-2 text-[11px] text-muted-foreground">
                  <span className="cap">{t.kind}</span>
                  <span>·</span>
                  <span>{(t.observe ?? []).length} readings</span>
                  <span className="ml-auto num">{when(t.recorded_at ?? t.created_at)}</span>
                </div>
              </ListItem>
            ))}
            {shown.length === 0 && !list.loading && (
              <Empty>
                <div className="max-w-64 text-center">
                  No tests yet. Plan one here or from a rule in Mechanics, run it in the Simulacrum, then record what you saw.
                </div>
              </Empty>
            )}
          </ScrollArea>
        </div>
        <ScrollArea className="min-h-0">
          {selected != null ? (
            <TestDetail key={selected} id={selected} onChanged={list.reload} />
          ) : (
            <Empty>Select a test</Empty>
          )}
        </ScrollArea>
      </div>
      <PlanDialog
        open={planning}
        onOpenChange={setPlanning}
        onPlanned={(id) => {
          list.reload();
          go({ screen: "tests", id });
        }}
      />
    </div>
  );
}

/** [p10, median, p90] as "median (p10–p90)"; lists of names joined. */
function fmtPred(v: Json): string {
  if (Array.isArray(v)) {
    if (v.length === 3 && v.every((x) => typeof x === "number")) return `${num(v[1])} (${num(v[0])}–${num(v[2])})`;
    return v.join(", ");
  }
  if (typeof v === "number") return num(v);
  if (v && typeof v === "object") return JSON.stringify(v);
  return String(v ?? "—");
}

function tolLabel(t: Json): string {
  switch (t?.kind) {
    case "exact":
      return "exact";
    case "popup":
      return "±1 or 0.1%";
    case "absolute":
      return `±${t.value}`;
    case "share":
      return "share of procs";
    case "range":
      return "10–90% ± 0.3 s";
    default:
      return t?.kind ?? "";
  }
}

function TestDetail({ id, onChanged }: { id: number; onChanged: () => void }) {
  const d = usePoll(() => api.test(id), 0, id);
  if (d.error) return <div className="p-6"><ErrorBox error={d.error} /></div>;
  const t = d.data;
  if (!t) return null;
  const p = t.plan ?? {};
  const hyps: Json[] = p.hypotheses ?? [];
  const observe: Json[] = p.observe ?? [];
  const isRule = t.kind === "rule";

  return (
    <div className="flex flex-col gap-4 p-6">
      <header className="flex flex-col gap-2">
        <span className="cap text-[12px] font-semibold text-primary">
          Test #{t.id} · {t.kind === "rule" ? "rule" : p.kind === "incoming" ? "incoming damage" : "build"}
        </span>
        <div className="flex flex-wrap items-center gap-3">
          <h2 className={cn("text-heading", isRule ? "num text-[22px]" : "cap text-[28px] font-bold")}>{t.subject}</h2>
          {p.rule_status && !t.verdict && <RuleBadge status={p.rule_status} />}
          {t.verdict ? <OutcomeTag outcome={t.verdict.outcome} /> : <Tag tone="brass">planned</Tag>}
        </div>
        <span className="text-[12px] text-muted-foreground">
          planned {when(t.created_at)}
          {t.recorded_at && <> · recorded {when(t.recorded_at)}</>}
          {t.data_version != null && <> · data v{t.data_version}</>}
        </span>
        {p.distinguishable === false && (
          <div className="chs max-w-3xl border-l-2 border-[#f2b56a] bg-[#e8a04a]/8 px-4 py-2 text-[13px]">
            These readings predict the same numbers here, so this test can't tell them apart.
          </div>
        )}
      </header>

      <div className="grid grid-cols-1 gap-4 2xl:grid-cols-[1fr_1fr]">
        <Section title="In the Simulacrum">
          <ol className="flex flex-col gap-2">
            {(p.steps ?? []).map((s: string, i: number) => (
              <li key={i} className="flex gap-3 text-[13px] leading-relaxed">
                <span className="num mt-0.5 flex size-5 shrink-0 items-center justify-center bg-secondary text-[11px] text-primary">
                  {i + 1}
                </span>
                <span>{s}</span>
              </li>
            ))}
          </ol>
        </Section>
        <Section title="Setup">
          <Row label="Weapon">{p.build?.weapon ?? "—"}</Row>
          {p.build?.frame?.warframe && <Row label="Warframe">{p.build.frame.warframe}</Row>}
          <Row label="Mods">
            {(p.build?.mods ?? []).length ? (p.build.mods as Json[]).map(modName).join(", ") : "none"}
          </Row>
          {(p.build?.arcanes ?? []).length > 0 && (
            <Row label="Arcanes">{(p.build.arcanes as Json[]).map(modName).join(", ")}</Row>
          )}
          {p.target && Object.keys(p.target).length > 0 && (
            <Row label="Target">
              <span className="num text-[12px]">{targetText(p.target)}</span>
            </Row>
          )}
          {p.scenario && (
            <Row label="Scenario">
              <span className="num text-[12px]">{targetText(p.scenario)}</span>
            </Row>
          )}
        </Section>
      </div>

      <Section title="What to read · what each reading predicts" flush>
        <div className="overflow-x-auto px-4">
          <table className="w-full text-[13px]">
            <thead>
              <tr className="cap text-left text-[11px] text-faint">
                <th className="py-2 pr-4 font-semibold">Reading on screen</th>
                <th className="py-2 pr-4 font-semibold">Tolerance</th>
                {hyps.map((h) => (
                  <th key={h.name} className="py-2 pr-4 font-semibold" title={h.statement}>
                    {h.name}
                  </th>
                ))}
                {t.observations && <th className="py-2 pr-4 font-semibold text-primary">Seen</th>}
              </tr>
            </thead>
            <tbody>
              {observe.map((o) => {
                const seen = (t.observations ?? []).find((x: Json) => x.key === o.key);
                return (
                  <tr key={o.key} className="border-t border-sidebar-border align-top">
                    <td className="py-2 pr-4">
                      <div>{o.what}</div>
                      <div className="num text-[11px] text-faint">
                        {o.key}
                        {p.samples_needed?.[o.key] != null && <> · count ≥ {p.samples_needed[o.key]}</>}
                      </div>
                    </td>
                    <td className="py-2 pr-4 text-[12px] text-muted-foreground">{tolLabel(o.tolerance)}</td>
                    {hyps.map((h) => (
                      <td key={h.name} className="num py-2 pr-4 text-heading">
                        {fmtPred(h.values?.[o.key])}
                      </td>
                    ))}
                    {t.observations && (
                      <td className="num py-2 pr-4 text-primary">
                        {seen ? fmtPred(seen.value) : "—"}
                        {seen?.samples != null && <span className="text-faint"> / {seen.samples}</span>}
                      </td>
                    )}
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </Section>

      {t.verdict ? (
        <Verdict v={t.verdict} />
      ) : (
        <RecordForm
          id={t.id}
          observe={observe}
          onDone={() => {
            d.reload();
            onChanged();
          }}
        />
      )}

      {(p.notes ?? []).length > 0 && (
        <Section title="Notes">
          <ul className="flex flex-col gap-1.5 text-[13px] text-muted-foreground">
            {p.notes.map((n: string, i: number) => (
              <li key={i}>· {n}</li>
            ))}
          </ul>
        </Section>
      )}
    </div>
  );
}

function targetText(t: Json): string {
  if (!t || typeof t !== "object") return String(t ?? "");
  const parts: string[] = [];
  if (t.enemy ?? t.unit) parts.push(String(t.enemy ?? t.unit));
  if (t.kind) parts.push(String(t.kind));
  if (t.level != null) parts.push(`level ${t.level}`);
  if (t.steel_path) parts.push("Steel Path");
  if (Array.isArray(t.enemies)) parts.push(t.enemies.map((e: Json) => `${e.count ?? 1}× ${e.unit}`).join(", "));
  return parts.length ? parts.join(" · ") : JSON.stringify(t);
}

/** "12.5" → 12.5; "Heat, Toxin" → ["Heat", "Toxin"]. */
function parseSeen(s: string): Json {
  const x = s.trim();
  if (x === "") return null;
  const n = Number(x.replace(/,/g, ""));
  if (!Number.isNaN(n) && /^[\d.,\-+e]+$/i.test(x)) return n;
  return x.split(/\s*,\s*/).filter(Boolean);
}

function RecordForm({ id, observe, onDone }: { id: number; observe: Json[]; onDone: () => void }) {
  const [vals, setVals] = useState<Record<string, string>>({});
  const [samples, setSamples] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);
  const filled = observe.filter((o) => (vals[o.key] ?? "").trim() !== "");

  const submit = async () => {
    const obs = filled.map((o) => {
      const x: Json = { key: o.key, value: parseSeen(vals[o.key]) };
      if (o.tolerance?.kind === "share" && samples[o.key]) x.samples = Number(samples[o.key]);
      return x;
    });
    setBusy(true);
    try {
      const r = await api.recordTest(id, obs);
      toast.success(r.change ? String(r.change) : `Recorded: ${r.verdict?.outcome ?? "done"}`);
      onDone();
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Section title="Record what you saw">
      <div className="flex flex-col gap-2.5">
        {observe.map((o) => (
          <div key={o.key} className="grid grid-cols-[1fr_180px_150px] items-center gap-3">
            <div className="min-w-0">
              <div className="text-[13px]">{o.what}</div>
              <div className="num text-[11px] text-faint">{o.key}</div>
            </div>
            <Input
              className="num"
              placeholder={o.tolerance?.kind === "share" ? "count of that proc" : "number"}
              value={vals[o.key] ?? ""}
              onChange={(e) => setVals({ ...vals, [o.key]: e.target.value })}
            />
            {o.tolerance?.kind === "share" ? (
              <Input
                className="num"
                placeholder="procs counted in all"
                value={samples[o.key] ?? ""}
                onChange={(e) => setSamples({ ...samples, [o.key]: e.target.value })}
              />
            ) : (
              <span />
            )}
          </div>
        ))}
        <div className="mt-1 flex items-center gap-3">
          <Button size="sm" disabled={busy || filled.length === 0} onClick={submit}>
            Record and judge
          </Button>
          <span className="text-[12px] text-faint">
            The engine checks which reading fits. One fits → the rule becomes measured; none → contradicted.
          </span>
        </div>
      </div>
    </Section>
  );
}

function Verdict({ v }: { v: Json }) {
  return (
    <Section title="Verdict" right={<OutcomeTag outcome={v.outcome} />}>
      {v.hypothesis && (
        <p className="mb-3 text-[14px]">
          Fits: <span className="cap font-semibold text-heading">{v.hypothesis}</span>
        </p>
      )}
      <div className="flex flex-col gap-2">
        {(v.checks ?? []).map((c: Json) => (
          <div
            key={c.hypothesis}
            className={cn("chs border px-3 py-2", c.consistent ? "border-[#86dda9]/40 bg-[#6fcf97]/6" : "border-input")}
          >
            <div className="flex items-center gap-2">
              <span className="cap text-[13px] font-semibold text-heading">{c.hypothesis}</span>
              <Tag tone={c.consistent ? "measured" : "bad"}>{c.consistent ? "fits" : "doesn't fit"}</Tag>
              <span className="text-[11px] text-faint">{(c.matched ?? []).length} readings match</span>
            </div>
            {(c.mismatched ?? []).map((m: Json) => (
              <div key={m.key} className="num mt-1 text-[12px] text-muted-foreground">
                {m.key}: saw {fmtPred(m.observed)}, predicted {fmtPred(m.predicted)} ({m.allowed})
              </div>
            ))}
          </div>
        ))}
      </div>
      {(v.unused ?? []).length > 0 && (
        <p className="mt-2 text-[12px] text-faint">Not used: {v.unused.join(", ")}</p>
      )}
    </Section>
  );
}

function PlanDialog({ open, onOpenChange, onPlanned }: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  onPlanned: (id: number) => void;
}) {
  const [kind, setKind] = useState<"rule" | "build" | "incoming">("rule");
  const rules = usePoll(api.mechanics, 0, open);
  const builds = usePoll(api.builds, 0, open);
  const testable: Json[] = useMemo(() => (rules.data?.rules ?? []).filter((r: Json) => r.testable), [rules.data]);
  const [rule, setRule] = useState("");
  const [build, setBuild] = useState("");
  const [enemy, setEnemy] = useState("Lancer");
  const [level, setLevel] = useState("100");
  const [busy, setBusy] = useState(false);
  const frames = (builds.data ?? []).filter((b) => b.build?.frame);

  const go = async () => {
    setBusy(true);
    try {
      const p =
        kind === "rule"
          ? await api.planTest(rule, null)
          : kind === "build"
            ? await api.planTest(null, build)
            : await api.planIncomingTest(build, enemy, Number(level) || 100);
      toast.success(`Test #${p.test} planned`);
      onOpenChange(false);
      onPlanned(p.test);
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(false);
    }
  };
  const ready = kind === "rule" ? !!rule : !!build;
  const pick = "chs flex h-9 w-full cursor-pointer items-center border border-input bg-card px-2.5 text-left text-[13px]";

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="ch sm:max-w-xl">
        <DialogHeader>
          <DialogTitle className="cap text-[20px] text-heading">Plan a Simulacrum test</DialogTitle>
          <DialogDescription>Writes the recipe and predictions. Nothing is simulated until you record.</DialogDescription>
        </DialogHeader>
        <Tabs value={kind} onValueChange={(v) => setKind(v as typeof kind)}>
          <TabsList variant="line">
            <TabsTrigger value="rule">A rule</TabsTrigger>
            <TabsTrigger value="build">A build's numbers</TabsTrigger>
            <TabsTrigger value="incoming">Incoming damage</TabsTrigger>
          </TabsList>
        </Tabs>
        <div className="flex max-h-72 flex-col gap-1 overflow-auto">
          {kind === "rule" &&
            testable.map((r) => (
              <button
                key={r.id}
                onClick={() => setRule(r.id)}
                className={cn(pick, rule === r.id && "border-primary/60 text-primary")}
              >
                <span className="num flex-1 truncate">{r.id}</span>
                <RuleBadge status={r.status} />
              </button>
            ))}
          {kind !== "rule" &&
            (kind === "incoming" ? frames : builds.data ?? []).map((b) => (
              <button
                key={b.name}
                onClick={() => setBuild(b.name)}
                className={cn(pick, build === b.name && "border-primary/60 text-primary")}
              >
                <span className="flex-1 truncate">{b.name}</span>
                <span className="text-[11px] text-faint">{b.build?.frame?.warframe ?? b.weapon}</span>
              </button>
            ))}
          {kind === "incoming" && frames.length === 0 && (
            <span className="text-[13px] text-faint">No saved build has a Warframe.</span>
          )}
        </div>
        {kind === "incoming" && (
          <div className="grid grid-cols-2 gap-3">
            <Input value={enemy} onChange={(e) => setEnemy(e.target.value)} placeholder="Enemy (e.g. Lancer)" />
            <Input className="num" value={level} onChange={(e) => setLevel(e.target.value)} placeholder="Level" />
          </div>
        )}
        <div className="flex justify-end gap-2">
          <Button variant="outline" size="sm" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button size="sm" disabled={!ready || busy} onClick={go}>
            Plan test
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
