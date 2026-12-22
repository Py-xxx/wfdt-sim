// Small shared pieces in the Orokin Ledger style: tags, stat tiles,
// panels, spreads, empty states, damage-type colours.
import type { ReactNode } from "react";
import { cn } from "@/lib/utils";
import type { Spread } from "@/lib/api";
import { num } from "@/lib/format";

/** A small chamfered label. `tone` picks the meaning colour. */
export function Tag({ tone = "plain", children, className }: {
  tone?: "plain" | "brass" | "wiki" | "measured" | "assumed" | "bad";
  children: ReactNode;
  className?: string;
}) {
  const t = {
    plain: "bg-secondary text-muted-foreground",
    brass: "bg-primary/15 text-primary",
    wiki: "bg-[#6ba7e8]/15 text-[#8ec0f2]",
    measured: "bg-[#6fcf97]/15 text-[#86dda9]",
    assumed: "bg-[#e8a04a]/15 text-[#f2b56a]",
    bad: "bg-[#e86b6b]/15 text-[#f28e8e]",
  }[tone];
  return (
    <span className={cn("chs cap inline-flex items-center px-2 py-0.5 text-[11px] font-semibold whitespace-nowrap", t, className)}>
      {children}
    </span>
  );
}

const JOB_TONE: Record<string, Parameters<typeof Tag>[0]["tone"]> = {
  running: "brass",
  done: "measured",
  failed: "bad",
  interrupted: "assumed",
};

export function JobBadge({ status }: { status: string }) {
  return <Tag tone={JOB_TONE[status] ?? "plain"}>{status}</Tag>;
}

/** Statuses arrive as "WikiStated" or "wiki_stated" depending on the source. */
export function RuleBadge({ status: raw }: { status: string }) {
  const s = raw.toLowerCase().replace("_", "");
  const tone = s === "wikistated" ? "wiki" : s === "measured" ? "measured" : s === "assumed" ? "assumed" : "bad";
  return <Tag tone={tone}>{s === "wikistated" ? "wiki" : s}</Tag>;
}

export function ConfidenceBadge({ level }: { level?: string }) {
  if (!level) return null;
  return <Tag tone={level === "high" ? "measured" : level === "low" ? "bad" : "assumed"}>{level} confidence</Tag>;
}

/** A stat tile: label, big number, small line under it. `lead` marks it with brass. */
export function Stat({ label, value, sub, tone, lead }: {
  label: string;
  value: ReactNode;
  sub?: ReactNode;
  tone?: string;
  lead?: boolean;
}) {
  return (
    <div className={cn("ch flex flex-col gap-1 border-t-2 bg-card px-3.5 py-3", lead ? "border-t-primary" : "border-t-input")}>
      <div className="cap text-[12px] text-muted-foreground">{label}</div>
      <div className={cn("num text-[22px] leading-7 text-heading", tone)}>{value}</div>
      {sub != null && sub !== false && <div className="num text-[11px] text-muted-foreground">{sub}</div>}
    </div>
  );
}

/** A small label over a number, for dense grids inside panels. */
export function Figure({ label, value, sub, tone }: { label: string; value: ReactNode; sub?: ReactNode; tone?: string }) {
  return (
    <div className="flex min-w-0 flex-col gap-0.5">
      <span className="cap text-[11px] text-faint">{label}</span>
      <span className={cn("num text-[17px] text-heading", tone)}>{value}</span>
      {sub != null && <span className="num text-[11px] text-muted-foreground">{sub}</span>}
    </div>
  );
}

/** "median (p10–p90)". */
export function SpreadText({ s, fmt = num }: { s?: Spread | null; fmt?: (v: number) => string }) {
  if (!s) return <span className="text-muted-foreground">—</span>;
  return (
    <span className="num">
      {fmt(s.median)}{" "}
      <span className="text-muted-foreground">
        ({fmt(s.p10)}–{fmt(s.p90)})
      </span>
    </span>
  );
}

export function Section({ title, right, children, className, flush }: {
  title: string;
  right?: ReactNode;
  children: ReactNode;
  className?: string;
  flush?: boolean;
}) {
  return (
    <section className={cn("ch bg-card", className)}>
      <header className="flex min-h-10 items-center justify-between gap-3 px-4 pt-3">
        <h3 className="cap text-[13px] font-semibold text-muted-foreground">{title}</h3>
        {right}
      </header>
      <div className={flush ? "pb-2" : "px-4 pt-2 pb-4"}>{children}</div>
    </section>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <div className="flex h-full min-h-32 items-center justify-center text-muted-foreground">{children}</div>;
}

export function ErrorBox({ error }: { error: string | null }) {
  if (!error) return null;
  return (
    <div className="chs bg-destructive/12 px-3 py-2 font-mono text-[12px] text-[#f28e8e]">{error}</div>
  );
}

/** A thin bar for shares (uptime, progress) inside table cells. */
export function Bar({ value, className, color }: { value: number; className?: string; color?: string }) {
  const w = Math.max(0, Math.min(1, value)) * 100;
  return (
    <div className={cn("h-1.5 w-full bg-secondary", className)}>
      <div className="h-full bg-primary" style={{ width: `${w}%`, background: color }} />
    </div>
  );
}

export function PageHeader({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="flex h-14 shrink-0 items-center justify-between border-b border-sidebar-border bg-sidebar px-6">
      <h1 className="cap text-[20px] font-bold text-heading">{title}</h1>
      <div className="flex items-center gap-2">{children}</div>
    </div>
  );
}

/** Damage-type colours (lightness varies too, not hue alone). */
export const ELEMENT: Record<string, string> = {
  Impact: "#afc0d8",
  Puncture: "#cfc6a0",
  Slash: "#e08a8a",
  Heat: "#f2a05c",
  Cold: "#9fd8ee",
  Electricity: "#c8b6ff",
  Toxin: "#7cd38a",
  Blast: "#e6c56a",
  Corrosive: "#b8d461",
  Gas: "#9ccfae",
  Magnetic: "#8ea0f2",
  Radiation: "#f0d27a",
  Viral: "#e58ac0",
  Void: "#e9e2c8",
  Tau: "#bfe3ff",
  True: "#e6e8ee",
};

export const elementColor = (k: string) => ELEMENT[k] ?? "#9aa3b5";

/** A stacked bar of damage by type, with the numbers under it. */
export function DamageBar({ parts }: { parts: Record<string, number> }) {
  const entries = Object.entries(parts).filter(([, v]) => v > 0);
  if (entries.length === 0) return null;
  return (
    <div className="flex flex-col gap-2">
      <div className="flex h-2.5 gap-0.5">
        {entries.map(([k, v]) => (
          <div key={k} style={{ flex: v, background: elementColor(k) }} title={`${k} ${num(v)}`} />
        ))}
      </div>
      <div className="num grid grid-cols-3 gap-x-2 gap-y-1 text-[11px]">
        {entries.map(([k, v]) => (
          <span key={k} style={{ color: elementColor(k) }}>
            {k} {num(v)}
          </span>
        ))}
      </div>
    </div>
  );
}
