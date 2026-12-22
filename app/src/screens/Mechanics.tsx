// Every rule the engine uses: status, written source, why it is assumed,
// alternative readings, linked tests and the stored runs that used it.
import { useMemo, useState } from "react";
import { api, usePoll, type Json } from "@/lib/api";
import { useNav } from "@/lib/nav";
import { Empty, ErrorBox, PageHeader, RuleBadge, Section, Tag } from "@/components/bits";
import { Chip, ConfirmButton, ListItem, Row, SourceLink } from "@/components/kit";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Input } from "@/components/ui/input";
import { Button } from "@/components/ui/button";
import { when } from "@/lib/format";
import { toast } from "sonner";

const STATUSES = [
  { key: "all", label: "All" },
  { key: "wikistated", label: "Wiki" },
  { key: "assumed", label: "Assumed" },
  { key: "measured", label: "Measured" },
  { key: "contradicted", label: "Contradicted" },
  { key: "recheck", label: "Re-check" },
];

const norm = (s: string) => String(s ?? "").toLowerCase().replace(/_/g, "");

export function Mechanics() {
  const { route, go } = useNav();
  const list = usePoll(api.mechanics, 0);
  const rules: Json[] = list.data?.rules ?? [];
  const [status, setStatus] = useState("all");
  const [area, setArea] = useState<string | null>(null);
  const [q, setQ] = useState("");

  const counts = useMemo(() => {
    const c: Record<string, number> = { all: rules.length, recheck: 0 };
    for (const r of rules) {
      c[norm(r.status)] = (c[norm(r.status)] ?? 0) + 1;
      if (r.needs_recheck) c.recheck++;
    }
    return c;
  }, [rules]);
  const areas = useMemo(() => {
    const a: Record<string, number> = {};
    for (const r of rules) a[r.area] = (a[r.area] ?? 0) + 1;
    return Object.entries(a).sort((x, y) => y[1] - x[1]);
  }, [rules]);

  const shown = rules.filter((r) => {
    if (status === "recheck" ? !r.needs_recheck : status !== "all" && norm(r.status) !== status) return false;
    if (area && r.area !== area) return false;
    const n = q.trim().toLowerCase();
    return !n || r.id.includes(n) || r.statement.toLowerCase().includes(n);
  });
  const selected = typeof route.id === "string" ? route.id : shown[0]?.id;

  return (
    <div className="flex h-full flex-col">
      <PageHeader title="Mechanics">
        <Tag tone="wiki">{counts.wikistated ?? 0} wiki</Tag>
        <Tag tone="assumed">{counts.assumed ?? 0} assumed</Tag>
        <Tag tone="measured">{counts.measured ?? 0} measured</Tag>
        <Tag tone="bad">{counts.contradicted ?? 0} contradicted</Tag>
      </PageHeader>
      <div className="grid min-h-0 flex-1 grid-cols-[minmax(420px,500px)_1fr]">
        <div className="flex min-h-0 flex-col border-r border-sidebar-border bg-[#0c0f14]">
          <div className="flex flex-col gap-2.5 border-b border-sidebar-border p-3">
            <Input placeholder="Filter rules: id or words" value={q} onChange={(e) => setQ(e.target.value)} />
            <div className="flex flex-wrap gap-1.5">
              {STATUSES.map((s) => (
                <Chip key={s.key} on={status === s.key} onClick={() => setStatus(s.key)} count={counts[s.key] ?? 0}>
                  {s.label}
                </Chip>
              ))}
            </div>
            <div className="flex flex-wrap gap-1">
              {areas.map(([a, n]) => (
                <button
                  key={a}
                  onClick={() => setArea(area === a ? null : a)}
                  className={
                    "num cursor-pointer px-1.5 py-0.5 text-[11px] " +
                    (area === a ? "bg-primary/15 text-primary" : "text-faint hover:text-foreground")
                  }
                >
                  {a}
                  <span className="opacity-60"> {n}</span>
                </button>
              ))}
            </div>
          </div>
          <ScrollArea className="min-h-0 flex-1">
            <ErrorBox error={list.error} />
            {shown.map((r) => (
              <ListItem key={r.id} active={r.id === selected} onClick={() => go({ screen: "mechanics", id: r.id })}>
                <div className="flex items-center gap-2">
                  <span className="num min-w-0 flex-1 truncate text-[12.5px] text-heading">{r.id}</span>
                  {r.needs_recheck && <Tag tone="assumed">re-check</Tag>}
                  {r.runs > 0 && <span className="num text-[11px] text-faint">{r.runs} runs</span>}
                  <RuleBadge status={r.status} />
                </div>
                <span className="line-clamp-1 text-[12px] text-muted-foreground">{r.statement}</span>
              </ListItem>
            ))}
            {shown.length === 0 && !list.loading && <Empty>No rule matches</Empty>}
          </ScrollArea>
        </div>
        <ScrollArea className="min-h-0">
          {selected ? <RuleDetail key={selected} id={selected} onChanged={list.reload} /> : <Empty>Select a rule</Empty>}
        </ScrollArea>
      </div>
    </div>
  );
}

function RuleDetail({ id, onChanged }: { id: string; onChanged: () => void }) {
  const { go } = useNav();
  const d = usePoll(() => api.mechanic(id), 0, id);
  const [planning, setPlanning] = useState(false);
  if (d.error) return <div className="p-6"><ErrorBox error={d.error} /></div>;
  const v = d.data;
  if (!v) return null;
  const r = v.rule;
  const o = v.override;
  const changed = v.registry_status && norm(v.registry_status) !== norm(r.status);
  const area = id.split(".")[0];

  const plan = async () => {
    setPlanning(true);
    try {
      const p = await api.planTest({ rule: id });
      toast.success(`Test #${p.test} planned`);
      go({ screen: "tests", id: p.test });
    } catch (e) {
      toast.error(String(e));
    } finally {
      setPlanning(false);
    }
  };

  return (
    <div className="flex flex-col gap-4 p-6">
      <header className="flex flex-col gap-2">
        <span className="cap text-[12px] font-semibold text-primary">{area}</span>
        <div className="flex flex-wrap items-center gap-3">
          <h2 className="num text-[22px] text-heading">{r.id}</h2>
          <RuleBadge status={r.status} />
          {changed && <span className="text-[12px] text-faint">registry: {String(v.registry_status).toLowerCase()}</span>}
        </div>
        <p className="max-w-3xl text-[15px] leading-relaxed">{r.statement}</p>
      </header>

      {r.note && (
        <div className="chs max-w-3xl border-l-2 border-[#f2b56a] bg-[#e8a04a]/8 px-4 py-3 text-[13px] leading-relaxed">
          <div className="cap mb-1 text-[11px] font-semibold text-[#f2b56a]">
            {norm(r.status) === "assumed" ? "Why it is assumed · what would settle it" : "Note"}
          </div>
          {r.note}
        </div>
      )}

      <div className="grid grid-cols-1 gap-4 2xl:grid-cols-2">
        <Section title="Source">
          <Row label="Written source">
            <SourceLink url={r.source} />
          </Row>
          {o && (
            <>
              <Row label="Set by tests">
                <span className="num">{(o.tests ?? []).map((t: number) => `#${t}`).join(", ") || "—"}</span>
              </Row>
              {o.adopted && (
                <Row label="Reading in use">
                  <Tag tone="measured">{o.adopted}</Tag>
                </Row>
              )}
              {o.needs_recheck && <Row label="Re-check because">{o.needs_recheck}</Row>}
              {o.data_version != null && (
                <Row label="Data version">
                  <span className="num">v{o.data_version}</span>
                </Row>
              )}
            </>
          )}
          <div className="mt-3 flex gap-2">
            {v.template && (
              <Button size="sm" onClick={plan} disabled={planning}>
                Plan a Simulacrum test
              </Button>
            )}
            {o && (
              <ConfirmButton
                label="Reset rule"
                title={`Reset ${r.id}?`}
                body={
                  <>
                    This clears what tests and patch notes set on the rule, so it goes back to its registry status
                    ({String(v.registry_status ?? "").toLowerCase()}). Future results use the registry reading. The tests
                    themselves stay in history.
                  </>
                }
                confirm="Reset"
                onConfirm={async () => {
                  await api.resetRule(id);
                  toast.success(`${id} reset`);
                  d.reload();
                  onChanged();
                }}
              />
            )}
          </div>
          {!v.template && (
            <p className="mt-2 text-[12px] text-faint">
              No built-in Simulacrum setup for this rule; Claude can plan one with a build that uses it.
            </p>
          )}
        </Section>

        {(v.alternatives ?? []).length > 0 && (
          <Section title="Readings a test can tell apart">
            <div className="flex flex-col gap-2">
              <Reading name="default" statement={r.statement} inUse={!o?.adopted} />
              {v.alternatives.map((a: Json) => (
                <Reading key={a.name} name={a.name} statement={a.statement} inUse={o?.adopted === a.name} />
              ))}
            </div>
          </Section>
        )}

        <Section title={`Tests · ${(v.tests ?? []).length}`}>
          {(v.tests ?? []).length === 0 ? (
            <span className="text-[13px] text-faint">No test yet.</span>
          ) : (
            v.tests.map((t: Json) => (
              <button
                key={t.test}
                onClick={() => go({ screen: "tests", id: t.test })}
                className="flex w-full cursor-pointer items-center gap-3 border-b border-sidebar-border py-1.5 text-left last:border-0 hover:text-heading"
              >
                <span className="num text-[12px] text-faint">#{t.test}</span>
                <span className="flex-1 text-[13px]">{t.status}</span>
                {t.outcome && <OutcomeTag outcome={t.outcome} />}
                <span className="num text-[11px] text-faint">{when(t.created_at)}</span>
              </button>
            ))
          )}
        </Section>

        <Section title={`Used by ${(v.runs ?? []).length} stored runs`}>
          {(v.runs ?? []).length === 0 ? (
            <span className="text-[13px] text-faint">No stored run lists this rule (runs saved before the rule list was kept show none).</span>
          ) : (
            <div className="flex max-h-64 flex-col overflow-auto">
              {v.runs.map((x: Json) => (
                <button
                  key={x.id}
                  onClick={() => go({ screen: "results", id: x.id })}
                  className="flex cursor-pointer items-center gap-3 border-b border-sidebar-border py-1.5 text-left last:border-0 hover:text-heading"
                >
                  <span className="num text-[12px] text-faint">#{x.id}</span>
                  <span className="flex-1 text-[13px]">{x.weapon ?? x.kind}</span>
                  <span className="num text-[11px] text-faint">{when(x.created_at)}</span>
                </button>
              ))}
            </div>
          )}
        </Section>
      </div>
    </div>
  );
}

function Reading({ name, statement, inUse }: { name: string; statement: string; inUse: boolean }) {
  return (
    <div className={"chs border px-3 py-2 " + (inUse ? "border-primary/50 bg-primary/8" : "border-input")}>
      <div className="mb-0.5 flex items-center gap-2">
        <span className="cap text-[13px] font-semibold text-heading">{name}</span>
        {inUse && <Tag tone="brass">in use</Tag>}
      </div>
      <p className="text-[12.5px] text-muted-foreground">{statement}</p>
    </div>
  );
}

const OUTCOME: Record<string, ["measured" | "assumed" | "bad" | "plain" | "brass", string]> = {
  supports_default: ["measured", "default confirmed"],
  supports_alternative: ["brass", "alternative fits"],
  inconclusive: ["assumed", "inconclusive"],
  contradicted: ["bad", "contradicted"],
  matches: ["measured", "matches"],
  differs: ["bad", "differs"],
};

export function OutcomeTag({ outcome }: { outcome: string }) {
  const [tone, label] = OUTCOME[outcome] ?? ["plain", outcome];
  return <Tag tone={tone}>{label}</Tag>;
}
