// Synergy views: the links a build's tags make, and an audit's measured
// worth, pair values and flags. Starting audits stays with Claude.

import { Empty, Section, Tag } from "@/components/bits";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import type { Json } from "@/lib/api";
import { num, objectiveLabel, when } from "@/lib/format";
import { cn } from "@/lib/utils";

const signed = (v: number) => `${v > 0 ? "+" : ""}${v.toFixed(1)}%`;

function Value({ v, noise, ok }: { v: number; noise: number; ok: boolean }) {
  return (
    <span className={cn("num", !ok ? "text-muted-foreground" : v > 0 ? "text-[#86dda9]" : v < 0 ? "text-[#f28e8e]" : "")}>
      {signed(v)} <span className="text-[11px] text-muted-foreground">±{noise.toFixed(1)}</span>
    </span>
  );
}

/** A finished audit_loadout report. */
export function AuditReport({ r }: { r: Json }) {
  const worth: Json[] = r.worth ?? [];
  const pairs: Json[] = r.pairs ?? [];
  const flags: string[] = r.flags ?? [];
  return (
    <div className="space-y-5">
      <p className="text-[12px] text-muted-foreground">
        {objectiveLabel(r.objective)} {num(r.value)} with everything · {r.runs_per_variant} runs per variant on the
        same seeds. Values inside the noise are shown grey: not distinguishable.
      </p>
      {flags.length > 0 && (
        <Section title="Flags">
          <ul className="space-y-1.5 text-[13px]">
            {flags.map((f, i) => (
              <li key={i} className="flex gap-2">
                <Tag tone={f.startsWith("anti-synergy") ? "bad" : f.startsWith("not measurable") ? "assumed" : "plain"}>
                  {f.split(":")[0]}
                </Tag>
                <span>{f.slice(f.indexOf(":") + 1).trim()}</span>
              </li>
            ))}
          </ul>
        </Section>
      )}
      <Section title="Worth of each part" flush>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Part</TableHead>
              <TableHead className="w-40 text-right">With vs without</TableHead>
              <TableHead className="w-32 text-right">Without it</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {worth.map((w) => (
              <TableRow key={w.part}>
                <TableCell>{w.part}</TableCell>
                <TableCell className="text-right">
                  <Value v={w.worth_pct} noise={w.noise_pct} ok={w.distinguishable} />
                </TableCell>
                <TableCell className="num text-right text-muted-foreground">{num(w.without)}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Section>
      <Section title="Pairs" flush>
        {pairs.length === 0 ? (
          <Empty>No linked pairs in this loadout.</Empty>
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Pair and link</TableHead>
                <TableHead className="w-36 text-right">Synergy</TableHead>
                <TableHead className="w-44 text-right">A with B / without</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {pairs.map((p, i) => (
                <TableRow key={i}>
                  <TableCell className="whitespace-normal">
                    <div>
                      {p.a} <span className="text-muted-foreground">+</span> {p.b}
                    </div>
                    {(p.links ?? []).map((l: string) => (
                      <div key={l} className="text-[11px] text-muted-foreground">
                        {l}
                      </div>
                    ))}
                    {(p.not_simulated ?? []).map((n: string) => (
                      <div key={n} className="text-[11px] text-[#f2b56a]">
                        not simulated: {n}
                      </div>
                    ))}
                  </TableCell>
                  <TableCell className="text-right">
                    <Value v={p.synergy_pct} noise={p.noise_pct} ok={p.distinguishable} />
                  </TableCell>
                  <TableCell className="num text-right text-muted-foreground">
                    {signed(p.a_with_b_pct)} / {signed(p.a_without_b_pct)}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </Section>
      {(r.assumed?.length ?? 0) > 0 && (
        <p className="text-[11px] text-muted-foreground">Assumed rules: {r.assumed.join(", ")}</p>
      )}
    </div>
  );
}

/** A build's Synergies tab: its links now, and its latest audit if Claude ran one. */
export function Synergies({ data }: { data: Json | null }) {
  if (!data) return <Empty>Reading links…</Empty>;
  const links: Json[] = data.links?.links ?? [];
  const parts: Json[] = data.links?.parts ?? [];
  const audit = data.audit;
  return (
    <div className="space-y-6">
      {audit ? (
        <div className="space-y-2">
          <h3 className="cap text-[13px] font-semibold text-heading">
            Last audit · job {audit.job} · {when(audit.finished_at)}
          </h3>
          <AuditReport r={audit.report} />
        </div>
      ) : (
        <p className="text-[12px] text-muted-foreground">
          No audit of this build yet. Ask Claude to run audit_loadout on it to measure each part and pair.
        </p>
      )}
      <Section title={`Links the tags make (${links.length})`}>
        {links.length === 0 ? (
          <Empty>No specific links between this build's parts.</Empty>
        ) : (
          <ul className="space-y-1 text-[13px]">
            {links.map((l, i) => (
              <li key={i} className="flex items-center gap-2">
                <Tag tone={l.kind === "hinders" ? "bad" : "brass"}>{l.kind}</Tag>
                <span>{l.link}</span>
              </li>
            ))}
          </ul>
        )}
      </Section>
      <Section title="Tags of each part" flush>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead className="w-56">Part</TableHead>
              <TableHead>Produces</TableHead>
              <TableHead>Uses</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {parts.map((p) => (
              <TableRow key={p.part}>
                <TableCell className="whitespace-normal">
                  {p.part}
                  {(p.not_simulated ?? []).map((n: string) => (
                    <div key={n} className="text-[11px] text-[#f2b56a]">
                      {n}
                    </div>
                  ))}
                </TableCell>
                <TableCell className="text-[12px] whitespace-normal text-muted-foreground">
                  {(p.produces ?? []).join(", ")}
                </TableCell>
                <TableCell className="text-[12px] whitespace-normal text-muted-foreground">
                  {(p.uses ?? []).join(", ")}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Section>
    </div>
  );
}
