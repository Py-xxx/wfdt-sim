// Small shared pieces: status badges, stat tiles, spreads, empty states.
import type { ReactNode } from "react";
import { Badge } from "@/components/ui/badge";
import { cn } from "@/lib/utils";
import type { Spread } from "@/lib/api";
import { num } from "@/lib/format";

const JOB_TONE: Record<string, string> = {
  running: "bg-primary/15 text-primary border-primary/30",
  queued: "bg-muted text-muted-foreground",
  done: "bg-emerald-500/15 text-emerald-400 border-emerald-500/30",
  failed: "bg-destructive/15 text-destructive border-destructive/30",
  cancelled: "bg-muted text-muted-foreground",
  interrupted: "bg-amber-500/15 text-amber-400 border-amber-500/30",
};

export function JobBadge({ status }: { status: string }) {
  return (
    <Badge variant="outline" className={cn("font-mono text-[11px] uppercase", JOB_TONE[status])}>
      {status}
    </Badge>
  );
}

const RULE_TONE: Record<string, string> = {
  WikiStated: "bg-sky-500/15 text-sky-400 border-sky-500/30",
  Measured: "bg-emerald-500/15 text-emerald-400 border-emerald-500/30",
  Assumed: "bg-amber-500/15 text-amber-400 border-amber-500/30",
  Contradicted: "bg-destructive/15 text-destructive border-destructive/30",
};

/** Statuses arrive as "WikiStated" or "wiki_stated" depending on the source. */
export function RuleBadge({ status: raw }: { status: string }) {
  const status = raw.includes("_") || raw === raw.toLowerCase()
    ? raw.split("_").map((w) => w[0].toUpperCase() + w.slice(1)).join("")
    : raw;
  const label = status === "WikiStated" ? "wiki" : status.toLowerCase();
  return (
    <Badge variant="outline" className={cn("font-mono text-[11px]", RULE_TONE[status])}>
      {label}
    </Badge>
  );
}

export function ConfidenceBadge({ level }: { level?: string }) {
  if (!level) return null;
  const tone =
    level === "high"
      ? "bg-emerald-500/15 text-emerald-400 border-emerald-500/30"
      : level === "low"
        ? "bg-destructive/15 text-destructive border-destructive/30"
        : "bg-amber-500/15 text-amber-400 border-amber-500/30";
  return (
    <Badge variant="outline" className={cn("font-mono text-[11px]", tone)}>
      {level} confidence
    </Badge>
  );
}

export function Stat({ label, value, sub, tone }: { label: string; value: ReactNode; sub?: ReactNode; tone?: string }) {
  return (
    <div className="rounded-md border bg-card px-3 py-2">
      <div className="text-[11px] uppercase tracking-wide text-muted-foreground">{label}</div>
      <div className={cn("num text-lg leading-7", tone)}>{value}</div>
      {sub != null && <div className="num text-[11px] text-muted-foreground">{sub}</div>}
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

export function Section({ title, right, children, className }: {
  title: string;
  right?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={cn("rounded-md border bg-card", className)}>
      <header className="flex h-9 items-center justify-between border-b px-3">
        <h3 className="text-[12px] font-medium uppercase tracking-wide text-muted-foreground">{title}</h3>
        {right}
      </header>
      <div className="p-3">{children}</div>
    </section>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <div className="flex h-full min-h-32 items-center justify-center text-muted-foreground">{children}</div>;
}

export function ErrorBox({ error }: { error: string | null }) {
  if (!error) return null;
  return (
    <div className="rounded-md border border-destructive/40 bg-destructive/10 px-3 py-2 font-mono text-[12px] text-destructive">
      {error}
    </div>
  );
}

/** A thin bar for shares (uptime, progress) inside table cells. */
export function Bar({ value, className }: { value: number; className?: string }) {
  const w = Math.max(0, Math.min(1, value)) * 100;
  return (
    <div className={cn("h-1.5 w-full rounded-full bg-muted", className)}>
      <div className="h-full rounded-full bg-primary" style={{ width: `${w}%` }} />
    </div>
  );
}

export function PageHeader({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="flex h-12 shrink-0 items-center justify-between border-b px-4">
      <h1 className="text-[15px] font-semibold">{title}</h1>
      <div className="flex items-center gap-2">{children}</div>
    </div>
  );
}
