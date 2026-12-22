// Simulacrum tests: the recipe, what each reading predicts, a form for what
// was seen, and the verdict that settles (or contradicts) a rule.
import { useMemo, useState } from "react";
import { FlaskConical } from "lucide-react";
import { api, usePoll, type Json, type PlanReq, type SavedBuild } from "@/lib/api";
import { PRESETS, type BuildNeed, type TestPreset } from "@/lib/presets";
import { useNav } from "@/lib/nav";
import { Empty, ErrorBox, PageHeader, RuleBadge, Section, Tag } from "@/components/bits";
import { Chip, ListItem, Row } from "@/components/kit";
import { OutcomeTag } from "@/screens/Mechanics";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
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
    case "spread":
      return "10–90%, widened 10%";
    default:
      return t?.kind ?? "";
  }
}

function TestDetail({ id, onChanged }: { id: number; onChanged: () => void }) {
  const d = usePoll(() => api.test(id), 0, id);
  const [recorded, setRecorded] = useState<Json | null>(null);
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
                    <div className="text-[10px] font-normal normal-case text-faint">median (10–90%)</div>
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
        <>
          <RuleChange subject={t.subject} isRule={isRule} recorded={recorded} />
          <Verdict v={t.verdict} />
        </>
      ) : (
        <RecordForm
          id={t.id}
          observe={observe}
          onDone={(r) => {
            setRecorded(r);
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

function RecordForm({ id, observe, onDone }: { id: number; observe: Json[]; onDone: (r: Json) => void }) {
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
      onDone(r);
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
              placeholder={
                o.tolerance?.kind === "share"
                  ? "count of that proc"
                  : o.tolerance?.kind === "spread" || o.tolerance?.kind === "range"
                    ? "median of 5 tries"
                    : "number"
              }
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

/** What the recording did to the rule: the change just made, else the rule's status now. */
function RuleChange({ subject, isRule, recorded }: { subject: string; isRule: boolean; recorded: Json | null }) {
  const { go } = useNav();
  const now = usePoll(() => (isRule ? api.mechanic(subject) : Promise.resolve(null)), 0, `${subject}:${recorded ? 1 : 0}`);
  const status = now.data?.rule?.status;
  if (!recorded && !status) return null;
  return (
    <div className="chs flex flex-wrap items-center gap-3 border-l-2 border-primary bg-primary/6 px-4 py-2.5 text-[13px]">
      {isRule && (
        <button
          className="num cursor-pointer text-heading hover:underline"
          onClick={() => go({ screen: "mechanics", id: subject })}
        >
          {subject}
        </button>
      )}
      {recorded?.status_before && recorded?.status_after ? (
        <span className="flex items-center gap-2">
          <RuleBadge status={recorded.status_before} />→<RuleBadge status={recorded.status_after} />
        </span>
      ) : (
        status && (
          <span className="flex items-center gap-2">
            now <RuleBadge status={status} />
          </span>
        )
      )}
      {recorded?.change && <span className="text-muted-foreground">{recorded.change}</span>}
      {(recorded?.stale_runs ?? []).length > 0 && (
        <span className="text-[12px] text-faint">{recorded.stale_runs.length} stored runs used it (see Data · stale)</span>
      )}
    </div>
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

const REALISMS = [
  { key: "", label: "plan default" },
  { key: "casual", label: "casual" },
  { key: "good", label: "good" },
  { key: "perfect", label: "perfect" },
] as const;

const OBSERVE_HINTS = [
  "fight.incoming.",
  "fight.companion.",
  "fight.frame.abilities.",
  "fight.enemies_per_swing",
  "fight.survival.",
];

/** Does a saved build fit what a preset needs? */
function fits(b: SavedBuild, need: BuildNeed): boolean {
  if (need === "frame") return !!b.build?.frame;
  if (need === "companion") return !!b.build?.companion;
  if (need === "melee") return !!b.build?.loadout?.melee || !!b.build?.heavy_at || /melee/i.test(b.notes ?? "");
  return true;
}

const NEED_LABEL: Record<BuildNeed, string> = {
  frame: "a build with a Warframe",
  companion: "a build with a companion",
  melee: "your melee build",
  any: "any build",
};

function PlanDialog({ open, onOpenChange, onPlanned }: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  onPlanned: (id: number) => void;
}) {
  const [kind, setKind] = useState<"fight" | "incoming">("fight");
  const rules = usePoll(api.mechanics, 0, open);
  const builds = usePoll(api.builds, 0, open);
  const settings = usePoll(api.settings, 0, open);
  const allRules: Json[] = rules.data?.rules ?? [];
  const scenarios: Json[] = settings.data?.scenarios ?? [];

  const [preset, setPreset] = useState<TestPreset | null>(null);
  const [rule, setRule] = useState("");
  const [build, setBuild] = useState("");
  const [scenario, setScenario] = useState("");
  const [observe, setObserve] = useState("");
  const [realism, setRealism] = useState("");
  const [overrides, setOverrides] = useState("");
  const [enemy, setEnemy] = useState("Lancer");
  const [level, setLevel] = useState("100");
  const [busy, setBusy] = useState(false);

  const applyPreset = (p: TestPreset) => {
    setPreset(p);
    setKind("fight");
    setRule(p.rule ?? "");
    setScenario(JSON.stringify(p.scenario, null, 2));
    setObserve(p.observe.join(", "));
    if (p.realism) {
      const { preset: name, ...rest } = p.realism;
      setRealism(name);
      setOverrides(Object.keys(rest).length ? JSON.stringify(rest) : "");
    } else {
      setRealism("");
      setOverrides("");
    }
  };

  const need: BuildNeed = preset?.need ?? (kind === "incoming" ? "frame" : "any");
  const list = useMemo(() => {
    const all = builds.data ?? [];
    return [...all.filter((b) => fits(b, need)), ...all.filter((b) => !fits(b, need))];
  }, [builds.data, need]);
  const ruleRow = allRules.find((r) => r.id === rule.trim());

  const request = (): PlanReq => {
    let sc: Json = null;
    if (scenario.trim()) {
      try {
        sc = JSON.parse(scenario);
      } catch (e) {
        throw new Error(`scenario JSON: ${e}`);
      }
    }
    let over: Json = {};
    if (overrides.trim()) {
      try {
        over = JSON.parse(overrides);
      } catch (e) {
        throw new Error(`realism overrides JSON: ${e}`);
      }
    }
    const hasOver = Object.keys(over).length > 0;
    const re: Json = realism ? (hasOver ? { preset: realism, ...over } : realism) : hasOver ? { preset: "perfect", ...over } : null;
    return {
      rule: rule.trim() || null,
      build: build || null,
      scenario: sc,
      observe: observe.split(/[\s,]+/).filter(Boolean),
      realism: re,
    };
  };

  const go = async () => {
    setBusy(true);
    try {
      const p = kind === "fight" ? await api.planTest(request()) : await api.planIncomingTest(build, enemy, Number(level) || 100);
      toast.success(`Test #${p.test} planned`);
      onOpenChange(false);
      onPlanned(p.test);
    } catch (e) {
      toast.error(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  const ready = kind === "fight" ? !!rule.trim() || !!build : !!build;
  const pick = "chs flex h-8 w-full cursor-pointer items-center gap-2 border border-input bg-card px-2.5 text-left text-[13px]";
  const label = "cap text-[11px] text-faint";

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="ch max-h-[92vh] overflow-y-auto sm:max-w-4xl">
        <DialogHeader>
          <DialogTitle className="cap text-[20px] text-heading">Plan a Simulacrum test</DialogTitle>
          <DialogDescription>
            Writes the recipe and the predicted 10–90% range of each reading. With a fight, the plan simulates it 200
            times under each reading of the rule.
          </DialogDescription>
        </DialogHeader>
        <Tabs value={kind} onValueChange={(v) => setKind(v as typeof kind)}>
          <TabsList variant="line">
            <TabsTrigger value="fight">Rule or build</TabsTrigger>
            <TabsTrigger value="incoming">Incoming damage (steady fire)</TabsTrigger>
          </TabsList>
        </Tabs>

        {kind === "fight" && (
          <div className="flex flex-col gap-1.5">
            <span className={label}>From the in-game test guide</span>
            <div className="flex flex-wrap gap-1.5">
              {PRESETS.map((p) => (
                <Chip key={p.key} on={preset?.key === p.key} onClick={() => applyPreset(p)}>
                  {p.label}
                </Chip>
              ))}
            </div>
            {preset && (
              <p className="chs border-l-2 border-primary bg-primary/6 px-3 py-2 text-[12.5px] leading-relaxed">
                {preset.how} <span className="text-faint">Bring {NEED_LABEL[preset.need]}.</span>
              </p>
            )}
          </div>
        )}

        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          <div className="flex min-w-0 flex-col gap-1.5">
            <span className={label}>
              Build {kind === "fight" && "(optional with a rule that has a built-in setup)"}
            </span>
            <div className="flex max-h-64 flex-col gap-1 overflow-auto">
              {list.map((b) => (
                <button
                  key={b.name}
                  onClick={() => setBuild(build === b.name ? "" : b.name)}
                  className={cn(pick, build === b.name && "border-primary/60 text-primary", !fits(b, need) && "opacity-50")}
                >
                  <span className="flex-1 truncate">{b.name}</span>
                  <span className="truncate text-[11px] text-faint">
                    {[b.build?.frame?.warframe, b.weapon, b.build?.companion?.name].filter(Boolean).join(" · ")}
                  </span>
                </button>
              ))}
              {list.length === 0 && <span className="text-[13px] text-faint">No saved builds yet (save one on Builds).</span>}
            </div>
          </div>

          {kind === "fight" ? (
            <div className="flex min-w-0 flex-col gap-2.5">
              <div className="flex flex-col gap-1.5">
                <span className={label}>Rule (optional with a build)</span>
                <div className="flex items-center gap-2">
                  <Input
                    className="num h-8"
                    list="plan-rules"
                    placeholder="e.g. enemy.burst_fire"
                    value={rule}
                    onChange={(e) => setRule(e.target.value)}
                  />
                  {ruleRow && <RuleBadge status={ruleRow.status} />}
                </div>
                <datalist id="plan-rules">
                  {allRules.map((r) => (
                    <option key={r.id} value={r.id} />
                  ))}
                </datalist>
                {ruleRow && <span className="line-clamp-2 text-[11.5px] text-muted-foreground">{ruleRow.statement}</span>}
              </div>
              <div className="flex flex-col gap-1.5">
                <div className="flex items-center gap-2">
                  <span className={label}>Fight (optional)</span>
                  {scenarios.length > 0 && (
                    <select
                      className="ml-auto h-6 border border-input bg-card px-1 text-[11px]"
                      value=""
                      onChange={(e) => {
                        const s = scenarios.find((x) => x.key === e.target.value);
                        if (s) {
                          const { name: _, ...rest } = s.scenario;
                          setScenario(JSON.stringify(rest, null, 2));
                        }
                      }}
                    >
                      <option value="">saved scenario…</option>
                      {scenarios.map((s) => (
                        <option key={s.key} value={s.key}>
                          {s.name ?? s.key}
                        </option>
                      ))}
                    </select>
                  )}
                </div>
                <Textarea
                  className="num min-h-24 text-[11.5px]"
                  placeholder='{"kind": "room", "level": 100, "duration": 20, "enemies": [{"unit": "Lancer", "count": 3}]}'
                  value={scenario}
                  onChange={(e) => setScenario(e.target.value)}
                />
              </div>
              <div className="flex flex-col gap-1.5">
                <span className={label}>Readings: keys or prefixes</span>
                <Input
                  className="num h-8 text-[12px]"
                  placeholder="fight.incoming.hits_per_10s, fight.companion."
                  value={observe}
                  onChange={(e) => setObserve(e.target.value)}
                />
                <div className="flex flex-wrap gap-1">
                  {OBSERVE_HINTS.map((h) => (
                    <button
                      key={h}
                      onClick={() => setObserve(observe.trim() ? `${observe.trim().replace(/,$/, "")}, ${h}` : h)}
                      className="num cursor-pointer px-1.5 py-0.5 text-[11px] text-faint hover:text-foreground"
                    >
                      + {h}
                    </button>
                  ))}
                </div>
              </div>
              <div className="flex flex-col gap-1.5">
                <span className={label}>How you play in that fight</span>
                <div className="flex flex-wrap items-center gap-1.5">
                  {REALISMS.map((r) => (
                    <Chip key={r.key} on={realism === r.key} onClick={() => setRealism(r.key)}>
                      {r.label}
                    </Chip>
                  ))}
                </div>
                <Input
                  className="num h-8 text-[12px]"
                  placeholder='overrides, e.g. {"player_movement": 0, "enemy_ai": false}'
                  value={overrides}
                  onChange={(e) => setOverrides(e.target.value)}
                />
                <span className="text-[11px] text-faint">
                  Plan default is perfect play. A preset also takes your measured values for fields it doesn't set.
                </span>
              </div>
            </div>
          ) : (
            <div className="flex flex-col gap-2.5">
              <span className="text-[12.5px] text-muted-foreground">
                The pre-M12 defence test: steady fire, no AI. For fights to compare with the game, use the guide's fire
                presets instead.
              </span>
              <Input value={enemy} onChange={(e) => setEnemy(e.target.value)} placeholder="Enemy (e.g. Lancer)" />
              <Input className="num" value={level} onChange={(e) => setLevel(e.target.value)} placeholder="Level" />
            </div>
          )}
        </div>
        <div className="flex justify-end gap-2">
          <Button variant="outline" size="sm" onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button size="sm" disabled={!ready || busy} onClick={go}>
            {busy ? "Planning…" : "Plan test"}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
