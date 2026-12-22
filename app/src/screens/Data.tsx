// Where the numbers come from: data version, each source file or wiki page
// with its revision, patch notes read, results that may be out of date, and
// the fields where the Public Export and the wiki disagree.
import { useState } from "react";
import { api, usePoll, type Json } from "@/lib/api";
import { useNav } from "@/lib/nav";
import { Empty, ErrorBox, PageHeader, Section, Stat, Tag } from "@/components/bits";
import { SourceLink } from "@/components/kit";
import { ScrollArea } from "@/components/ui/scroll-area";
import { when } from "@/lib/format";
import { cn } from "@/lib/utils";

const SOURCE: Record<string, string> = { public_export: "Public Export", wiki: "Wiki" };

export function Data() {
  const d = usePoll(api.data, 0);
  const v = d.data;
  return (
    <div className="flex h-full flex-col">
      <PageHeader title="Data">
        {v?.data && (
          <>
            <Tag tone="brass">data v{v.data.id}</Tag>
            <span className="text-muted-foreground">imported {when(v.data.imported)}</span>
          </>
        )}
      </PageHeader>
      <ScrollArea className="min-h-0 flex-1">
        <div className="flex flex-col gap-4 p-6">
          <ErrorBox error={d.error} />
          {v && (
            <>
              <div className="grid grid-cols-3 gap-3 xl:grid-cols-6">
                <Stat lead label="Weapons" value={v.counts.weapons} sub={`${v.counts.attacks} attacks`} />
                <Stat label="Mods" value={v.counts.mods} />
                <Stat label="Arcanes" value={v.counts.arcanes} />
                <Stat label="Warframes" value={v.counts.warframes} />
                <Stat label="Enemies" value={v.counts.enemies} />
                <Stat label="Companions" value={v.counts.companions} />
                <Stat label="Conflicts" value={v.counts.source_conflicts} sub="export vs wiki" />
              </div>
              <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
                <Sources sources={v.sources ?? []} />
                <div className="flex flex-col gap-4">
                  <Patches notes={v.patches ?? []} recheck={v.rules_needing_recheck ?? []} />
                  <Stale stale={v.stale ?? []} />
                </div>
              </div>
              <Conflicts groups={v.conflict_groups ?? []} />
            </>
          )}
        </div>
      </ScrollArea>
    </div>
  );
}

function Sources({ sources }: { sources: Json[] }) {
  return (
    <Section
      title="Sources"
      right={
        <span className="text-[12px] text-faint">
          refresh with <code className="num text-muted-foreground">thicc sync --wiki</code>
        </span>
      }
    >
      <table className="w-full text-[13px]">
        <thead>
          <tr className="cap text-left text-[11px] text-faint">
            <th className="py-1.5 pr-3 font-semibold">From</th>
            <th className="py-1.5 pr-3 font-semibold">File or page</th>
            <th className="py-1.5 pr-3 font-semibold">Updated</th>
          </tr>
        </thead>
        <tbody>
          {sources.map((s) => (
            <tr key={s.source + s.name} className="border-t border-sidebar-border align-top">
              <td className="py-1.5 pr-3">
                <Tag tone={s.source === "wiki" ? "wiki" : "plain"}>{SOURCE[s.source] ?? s.source}</Tag>
              </td>
              <td className="py-1.5 pr-3">
                {s.source === "wiki" ? (
                  <SourceLink url={`https://wiki.warframe.com/w/${s.name.replace(/ /g, "_")}?oldid=${s.hash}`} />
                ) : (
                  <div className="flex flex-col">
                    <span>{s.name}</span>
                    <span className="num truncate text-[10.5px] text-faint" title={s.hash}>
                      {s.hash}
                    </span>
                  </div>
                )}
              </td>
              <td className="num py-1.5 pr-3 text-[11px] whitespace-nowrap text-muted-foreground">{when(s.updated_at)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </Section>
  );
}

function Patches({ notes, recheck }: { notes: Json[]; recheck: Json[] }) {
  const { go } = useNav();
  return (
    <Section
      title="Patch notes read"
      right={<span className="text-[12px] text-faint">Claude checks them with watch_patches</span>}
    >
      {recheck.length > 0 && (
        <div className="chs mb-3 border-l-2 border-[#f2b56a] bg-[#e8a04a]/8 px-3 py-2">
          <div className="cap mb-1 text-[11px] font-semibold text-[#f2b56a]">Rules to re-check</div>
          {recheck.map((r) => (
            <button
              key={r.rule}
              onClick={() => go({ screen: "mechanics", id: r.rule })}
              className="block cursor-pointer text-left text-[12.5px] hover:text-heading"
            >
              <span className="num">{r.rule}</span> <span className="text-muted-foreground">· {r.why}</span>
            </button>
          ))}
        </div>
      )}
      {notes.length === 0 ? (
        <span className="text-[13px] text-faint">None read yet.</span>
      ) : (
        <div className="flex max-h-72 flex-col overflow-auto">
          {notes.map((n) => {
            const flagged: Json[] = Array.isArray(n.flagged) ? n.flagged : [];
            return (
              <div key={n.id} className="border-b border-sidebar-border py-1.5 last:border-0">
                <div className="flex items-center gap-2">
                  <span className="flex-1 text-[13px]">{n.title}</span>
                  {flagged.length > 0 && <Tag tone="assumed">{flagged.length} flagged</Tag>}
                  <span className="num text-[11px] text-faint">{when(n.read_at)}</span>
                </div>
                {flagged.map((f) => (
                  <button
                    key={f.rule}
                    onClick={() => go({ screen: "mechanics", id: f.rule })}
                    className="num block cursor-pointer text-left text-[11.5px] text-muted-foreground hover:text-heading"
                  >
                    → {f.rule}
                  </button>
                ))}
              </div>
            );
          })}
        </div>
      )}
    </Section>
  );
}

function Stale({ stale }: { stale: Json[] }) {
  const { go } = useNav();
  return (
    <Section title={`Results that may be out of date · ${stale.length}`}>
      {stale.length === 0 ? (
        <span className="text-[13px] text-faint">Every stored result uses today's rules and data.</span>
      ) : (
        <div className="flex max-h-64 flex-col overflow-auto">
          {stale.map((s) => (
            <button
              key={s.run}
              onClick={() => go({ screen: "results", id: s.run })}
              className="flex cursor-pointer gap-3 border-b border-sidebar-border py-1.5 text-left last:border-0 hover:text-heading"
            >
              <span className="num text-[12px] text-faint">#{s.run}</span>
              <span className="flex-1 text-[12.5px]">{s.reasons.join("; ")}</span>
              <span className="num text-[11px] text-faint">{when(s.created_at)}</span>
            </button>
          ))}
        </div>
      )}
    </Section>
  );
}

function Conflicts({ groups }: { groups: Json[] }) {
  const [pick, setPick] = useState<Json | null>(null);
  const rows = usePoll(
    () => (pick ? api.conflicts(pick.kind, pick.field, 300) : Promise.resolve({ conflicts: [] })),
    0,
    pick ? pick.kind + pick.field : null,
  );
  const fieldGroups = groups.reduce<Record<string, Json[]>>((m, g) => {
    (m[`${g.kind}|${g.field}`] ??= []).push(g);
    return m;
  }, {});

  return (
    <Section
      title="Where the Public Export and the wiki disagree"
      right={<span className="text-[12px] text-faint">the merge keeps one value per field; both are stored</span>}
    >
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[340px_1fr]">
        <div className="flex max-h-[420px] flex-col overflow-auto">
          {Object.entries(fieldGroups).map(([k, gs]) => {
            const [kind, field] = k.split("|");
            const total = gs.reduce((n, g) => n + g.count, 0);
            const on = pick?.kind === kind && pick?.field === field;
            return (
              <button
                key={k}
                onClick={() => setPick({ kind, field })}
                className={cn(
                  "flex cursor-pointer items-center gap-2 border-b border-l-2 border-b-sidebar-border px-2 py-1.5 text-left",
                  on ? "border-l-primary bg-sidebar-accent" : "border-l-transparent hover:bg-accent/40",
                )}
              >
                <span className="cap w-16 text-[11px] text-faint">{kind}</span>
                <span className="num flex-1 truncate text-[12px]">{field}</span>
                {gs.map((g) => (
                  <Tag key={g.resolution} tone={g.resolution === "wiki" ? "wiki" : "plain"}>
                    {g.count} {g.resolution === "wiki" ? "wiki" : "export"}
                  </Tag>
                ))}
                <span className="num w-8 text-right text-[11px] text-faint">{total}</span>
              </button>
            );
          })}
        </div>
        <div className="max-h-[420px] min-w-0 overflow-auto">
          {!pick ? (
            <Empty>Pick a field to see each item's values</Empty>
          ) : (
            <table className="w-full text-[12.5px]">
              <thead>
                <tr className="cap text-left text-[11px] text-faint">
                  <th className="py-1.5 pr-3 font-semibold">Item</th>
                  <th className="py-1.5 pr-3 font-semibold">Public Export</th>
                  <th className="py-1.5 pr-3 font-semibold">Wiki</th>
                </tr>
              </thead>
              <tbody>
                {(rows.data?.conflicts ?? []).map((c: Json) => {
                  const val = (src: string) => c.values.find((x: Json) => x.source === src);
                  const cell = (src: string) => {
                    const x = val(src);
                    const used = c.resolution === src;
                    return (
                      <td className={cn("num py-1.5 pr-3", used ? "text-heading" : "text-faint")}>
                        {x ? short(x.value) : "—"}
                        {used && <span className="ml-1.5 text-[10px] text-primary">used</span>}
                      </td>
                    );
                  };
                  return (
                    <tr key={c.id + c.field} className="border-t border-sidebar-border align-top">
                      <td className="py-1.5 pr-3">{c.name}</td>
                      {cell("public_export")}
                      {cell("wiki")}
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      </div>
    </Section>
  );
}

function short(v: Json): string {
  if (typeof v === "number") return String(Math.round(v * 1000) / 1000);
  if (v && typeof v === "object")
    return Object.entries(v)
      .map(([k, x]) => `${k} ${typeof x === "number" ? Math.round(x * 100) / 100 : JSON.stringify(x)}`)
      .join(" · ");
  return String(v);
}
