// Mod and arcane cards: our own frame around the wiki's art. Frame colour
// is rarity, the chip is drain in its slot plus polarity, diamonds are rank.
import type { ReactNode } from "react";
import { useArt, type Json } from "@/lib/api";
import { cn } from "@/lib/utils";

export const RARITY: Record<string, { frame: string; ink: string; label: string }> = {
  Common: { frame: "#b5804f", ink: "#e7c9a8", label: "Common" },
  Uncommon: { frame: "#c4cbd6", ink: "#e6e8ee", label: "Uncommon" },
  Rare: { frame: "#e0be6a", ink: "#f2e3bc", label: "Rare" },
  Legendary: { frame: "#d8d0ff", ink: "#e9e4ff", label: "Primed" },
};
export const rarity = (r?: string) => RARITY[r ?? ""] ?? RARITY.Common;

/** Our own simple polarity marks (not the game's glyphs). */
export function Polarity({ p, className }: { p?: string; className?: string }) {
  const path: Record<string, ReactNode> = {
    Madurai: <path d="M2 3 L6 10 L10 3" />,
    Naramon: (
      <>
        <path d="M1.5 6 H10.5" />
        <circle cx="6" cy="6" r="1.8" />
      </>
    ),
    Vazarin: <path d="M3 2 H6 A4 4 0 0 1 6 10 H3 Z" />,
    Zenurik: <path d="M2 9 L6 3 L10 9" />,
    Unairu: <path d="M2 10 V4 L6 2 L10 4 V10" />,
    Penjaga: <path d="M2 2 L10 10 M10 2 L2 10" />,
    Umbra: <circle cx="6" cy="6" r="4" />,
  };
  if (!p || !path[p]) return null;
  return (
    <svg
      viewBox="0 0 12 12"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.6}
      className={cn("size-[11px] shrink-0", className)}
      role="img"
      aria-label={p}
    >
      {path[p]}
    </svg>
  );
}

export function Pips({ rank, max, color }: { rank: number; max: number; color: string }) {
  return (
    <div className="flex items-center gap-[5px]">
      {Array.from({ length: max }, (_, i) => (
        <div key={i} className="pip" style={{ background: i < rank ? color : "#2a303c" }} />
      ))}
    </div>
  );
}

/** A mod card. `drain` is what it costs in its slot (may differ from c.drain). */
export function ModCard({ c, drain, selected, onClick, className }: {
  c: Json;
  drain?: number;
  selected?: boolean;
  onClick?: () => void;
  className?: string;
}) {
  const art = useArt(c?.name);
  if (!c) return <EmptySlot className={className} />;
  const r = rarity(c.rarity);
  const d = drain ?? c.drain;
  const Tag = onClick ? "button" : "div";
  return (
    <Tag
      onClick={onClick}
      aria-label={c.name}
      aria-pressed={onClick ? !!selected : undefined}
      className={cn(
        "ch block w-full p-[3px] text-left outline-none focus-visible:ring-2 focus-visible:ring-primary",
        onClick && "cursor-pointer",
        className,
      )}
      style={{ background: selected ? "var(--primary)" : "transparent" }}
    >
      <div className="ch p-[2px]" style={{ background: c.missing ? "#e86b6b" : r.frame }}>
        <div className="ch flex h-[256px] flex-col bg-[#12151c]">
          <div className="relative h-[110px] shrink-0 overflow-hidden bg-[#161a23]">
            {art && <img src={art} alt="" className="size-full object-cover" />}
            <div className="absolute inset-0 bg-gradient-to-b from-transparent from-45% to-[#12151c]" />
            {!c.missing && (
              <div
                className="num absolute top-1.5 right-1.5 flex items-center gap-1 bg-[#0a0c10]/90 px-1.5 py-0.5 text-[12px]"
                style={{ color: d < c.drain ? "#86dda9" : d > c.drain ? "#f28e8e" : "#e6e8ee" }}
                title={`drain ${d} in this slot (${c.drain} unpolarized)`}
              >
                {d}
                <Polarity p={c.polarity} />
              </div>
            )}
          </div>
          <div className="flex flex-1 flex-col gap-1.5 px-2.5 pt-1 pb-2.5">
            <span className="cap text-[15px] leading-[1.05] font-semibold" style={{ color: r.ink }}>
              {c.name}
            </span>
            <span className="flex-1 overflow-hidden text-[12px] leading-[1.4] whitespace-pre-line text-[#c9ced8]">
              {c.missing ? "Not in the data" : c.text}
            </span>
            {!c.missing && (
              <div className="flex items-center">
                <Pips rank={c.rank} max={c.max_rank} color={r.frame} />
                <span className="num ml-auto text-[10px] text-muted-foreground">R{c.rank}</span>
              </div>
            )}
          </div>
        </div>
      </div>
    </Tag>
  );
}

export function EmptySlot({ className }: { className?: string }) {
  return (
    <div className={cn("ch p-[3px]", className)}>
      <div className="ch flex h-[260px] items-center justify-center border border-dashed border-input bg-card/40">
        <span className="cap text-[12px] text-faint">empty</span>
      </div>
    </div>
  );
}

/** An arcane: wide, art on the left. */
export function ArcaneCard({ c }: { c: Json }) {
  const art = useArt(c?.name);
  const r = rarity(c?.rarity);
  return (
    <div className="ch flex-1 basis-[280px] p-[2px]" style={{ background: c?.missing ? "#e86b6b" : r.frame }}>
      <div className="ch flex h-[68px] items-center gap-3.5 bg-[#12151c] py-2 pr-4 pl-2">
        <div className="flex h-[60px] w-[84px] shrink-0 items-center justify-center">
          {art && <img src={art} alt="" className="max-h-full max-w-full object-contain" />}
        </div>
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <span className="cap text-[11px] text-muted-foreground">
            Arcane · {r.label}
            {c?.arcane ? ` · ${c.arcane}` : ""}
          </span>
          <span className="cap truncate text-[17px] font-semibold" style={{ color: r.ink }}>
            {c?.name}
          </span>
        </div>
        {c && !c.missing && (
          <span className="num text-[12px] text-muted-foreground">
            R{c.rank}/{c.max_rank}
          </span>
        )}
      </div>
    </div>
  );
}

/** A small square thumbnail with a rarity edge, for lists. */
export function Thumb({ name, frame, contain, className }: {
  name: string;
  frame?: string;
  contain?: boolean;
  className?: string;
}) {
  const art = useArt(name);
  return (
    <div
      className={cn("flex size-10 shrink-0 items-center justify-center overflow-hidden bg-secondary", className)}
      style={{ border: `1px solid ${frame ?? "#2a303c"}` }}
    >
      {art && <img src={art} alt="" className={cn("size-full", contain ? "object-contain" : "object-cover")} />}
    </div>
  );
}
