/** Compact numbers for dense tables: 1234567 -> 1.23M, 0.745 -> 0.745. */
export function num(v: number | null | undefined, digits = 3): string {
  if (v === null || v === undefined || Number.isNaN(v)) return "—";
  if (!Number.isFinite(v)) return v > 0 ? "∞" : "-∞";
  const a = Math.abs(v);
  if (a >= 1e9) return (v / 1e9).toFixed(2) + "B";
  if (a >= 1e6) return (v / 1e6).toFixed(2) + "M";
  if (a >= 1e4) return (v / 1e3).toFixed(1) + "k";
  if (a >= 100) return v.toFixed(0);
  return Number(v.toPrecision(digits)).toString();
}

export function pct(v: number | null | undefined, digits = 0): string {
  if (v === null || v === undefined || Number.isNaN(v)) return "—";
  return (v * 100).toFixed(digits) + "%";
}

export function secs(v: number | null | undefined): string {
  if (v === null || v === undefined || Number.isNaN(v)) return "—";
  return v < 10 ? v.toFixed(2) + " s" : v.toFixed(1) + " s";
}

/** "2026-12-22T10:04:05Z" -> "Dec 22 10:04". */
export function when(iso: string | null | undefined): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
}

export function objectiveLabel(o: string | undefined): string {
  switch (o) {
    case "time_to_kill":
      return "time to kill";
    case "clear_time":
      return "clear time";
    case "sustained_dps":
      return "sustained DPS";
    case "burst_dps":
      return "burst DPS";
    default:
      return (o ?? "").replace(/_/g, " ");
  }
}

/** Objectives measured in seconds read better as times. */
export function objectiveValue(o: string | undefined, v: number | null | undefined): string {
  return o === "time_to_kill" || o === "clear_time" ? secs(v) : num(v);
}

/** A build mod is a name or {mod, rank} or {custom: {...}}. */
export function modName(m: unknown): string {
  if (typeof m === "string") return m;
  if (m && typeof m === "object") {
    const o = m as Record<string, unknown>;
    if (typeof o.mod === "string") return o.rank != null ? `${o.mod} (r${o.rank})` : o.mod;
    if (typeof o.name === "string") return o.name;
    if (o.custom && typeof o.custom === "object") return String((o.custom as Record<string, unknown>).name ?? "custom");
  }
  return "?";
}
