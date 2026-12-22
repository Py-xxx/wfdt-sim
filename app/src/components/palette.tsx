// Cmd/Ctrl+K: jump to a screen, a saved build, a rule or a game item. The
// right pane previews whatever is highlighted.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { BookOpen, Boxes, Crosshair, Database, FlaskConical, ListChecks, Search, SlidersHorizontal } from "lucide-react";
import type { Screen } from "@/lib/nav";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Command, CommandEmpty, CommandGroup, CommandItem, CommandList } from "@/components/ui/command";
import { Command as CommandPrimitive } from "cmdk";
import { api, useArt, type Json } from "@/lib/api";
import { useNav } from "@/lib/nav";
import { RuleBadge, Tag } from "@/components/bits";
import { Pips, Polarity, Thumb, rarity } from "@/components/mods";

type Entry =
  | { key: string; type: "screen"; label: string; screen: Screen }
  | { key: string; type: "build"; name: string; weapon: string }
  | { key: string; type: "rule"; id: string; status: string; statement: string }
  | { key: string; type: "item"; kind: string; name: string; info: string; id: string };

const GROUPS: [string, (e: Entry) => boolean][] = [
  ["Screens", (e) => e.type === "screen"],
  ["Saved builds", (e) => e.type === "build"],
  ["Mods", (e) => e.type === "item" && e.kind === "mod"],
  ["Arcanes", (e) => e.type === "item" && e.kind === "arcane"],
  ["Weapons", (e) => e.type === "item" && e.kind === "weapon"],
  ["Warframes", (e) => e.type === "item" && e.kind === "warframe"],
  ["Enemies", (e) => e.type === "item" && e.kind === "enemy"],
  ["Companions", (e) => e.type === "item" && e.kind === "companion"],
  ["Rules", (e) => e.type === "rule"],
];
const ICON: Record<Screen, typeof ListChecks> = {
  jobs: ListChecks,
  builds: Boxes,
  results: Crosshair,
  mechanics: BookOpen,
  tests: FlaskConical,
  data: Database,
  settings: SlidersHorizontal,
};

export function Palette({ open, setOpen }: { open: boolean; setOpen: (v: boolean) => void }) {
  const { go } = useNav();
  const [q, setQ] = useState("");
  const [res, setRes] = useState<Json>({ builds: [], rules: [], items: [] });
  const [searched, setSearched] = useState("");
  const [active, setActive] = useState("");

  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() === "k" && (e.metaKey || e.ctrlKey)) {
        e.preventDefault();
        setOpen(!open);
      }
    };
    document.addEventListener("keydown", down);
    return () => document.removeEventListener("keydown", down);
  }, [open, setOpen]);

  useEffect(() => {
    let live = true;
    const t = setTimeout(() => {
      api
        .search(q)
        .then((r) => {
          if (live) {
            setRes(r);
            setSearched(q);
          }
        })
        .catch(() => live && setSearched(q));
    }, 120);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [q]);

  const entries: Entry[] = useMemo(() => {
    const out: Entry[] = [];
    for (const [label, screen] of [
      ["Jobs", "jobs"],
      ["Builds", "builds"],
      ["Results", "results"],
      ["Mechanics", "mechanics"],
      ["Tests", "tests"],
      ["Data", "data"],
      ["Settings", "settings"],
    ] as const) {
      if (q && label.toLowerCase().includes(q.toLowerCase())) out.push({ key: `screen:${screen}`, type: "screen", label, screen });
    }
    for (const b of res.builds ?? []) out.push({ key: `build:${b.name}`, type: "build", ...b });
    for (const it of res.items ?? []) out.push({ key: `item:${it.kind}:${it.id}`, type: "item", ...it, info: tidy(it.info) });
    for (const r of res.rules ?? []) out.push({ key: `rule:${r.id}`, type: "rule", ...r });
    return out;
  }, [res, q]);
  const current = entries.find((e) => e.key === active) ?? entries[0];

  const close = () => {
    setOpen(false);
    setQ("");
  };
  const choose = (e: Entry) => {
    if (e.type === "screen") go({ screen: e.screen });
    else if (e.type === "build") go({ screen: "builds", id: e.name });
    else if (e.type === "rule") go({ screen: "mechanics", id: e.id });
    else return; // items stay in the preview
    close();
  };
  const counts = (k: Entry["type"]) => entries.filter((e) => e.type === k).length;

  return (
    <Dialog open={open} onOpenChange={(v) => (v ? setOpen(true) : close())}>
      <DialogContent
        className="ch top-[12%] translate-y-0 gap-0 overflow-hidden border-0 bg-[#0f1218] p-0 sm:max-w-[1000px]"
        showCloseButton={false}
      >
        <DialogTitle className="sr-only">Search</DialogTitle>
        <DialogDescription className="sr-only">Screens, saved builds, game items and rules</DialogDescription>
        <Command shouldFilter={false} value={current?.key ?? ""} onValueChange={setActive} className="bg-transparent">
          <div className="flex h-[60px] items-center gap-3 border-b border-border px-5">
            <Search className="size-[18px] text-primary" />
            <CommandPrimitive.Input
              value={q}
              onValueChange={setQ}
              placeholder="Builds, mods, weapons, Warframes, enemies, rules…"
              className="h-full flex-1 bg-transparent text-[18px] text-heading outline-none placeholder:text-faint"
            />
          </div>
          <div className="flex h-[520px]">
            <CommandList className="max-h-none w-[54%] shrink-0 overflow-y-auto border-r border-border p-2">
              <CommandEmpty className="py-10 text-center text-muted-foreground">
                {!q ? "Type to search" : searched === q ? "Nothing found." : "Searching…"}
              </CommandEmpty>
              {GROUPS.map(([heading, f]) => {
                const list = entries.filter(f);
                if (list.length === 0) return null;
                return (
                  <CommandGroup
                    key={heading}
                    heading={heading}
                    className="[&_[cmdk-group-heading]]:cap [&_[cmdk-group-heading]]:text-[11px] [&_[cmdk-group-heading]]:text-faint"
                  >
                    {list.map((e) => (
                      <CommandItem
                        key={e.key}
                        value={e.key}
                        onSelect={() => choose(e)}
                        className="chs min-h-12 gap-3 border-l-2 border-transparent px-3 data-[selected=true]:border-primary data-[selected=true]:bg-accent"
                      >
                        <Row e={e} />
                      </CommandItem>
                    ))}
                  </CommandGroup>
                );
              })}
            </CommandList>
            <div className="min-w-0 flex-1 overflow-y-auto p-6">{current && <Preview e={current} />}</div>
          </div>
          <div className="num flex gap-5 border-t border-border px-5 py-2.5 text-[11px] text-faint">
            <span>
              <span className="text-[#c9ced8]">↑ ↓</span> move
            </span>
            <span>
              <span className="text-[#c9ced8]">↵</span> open
            </span>
            <span>
              <span className="text-[#c9ced8]">esc</span> close
            </span>
            <span className="ml-auto">
              {counts("item")} items · {counts("build")} builds · {counts("rule")} rules
            </span>
          </div>
        </Command>
      </DialogContent>
    </Dialog>
  );
}

function Row({ e }: { e: Entry }) {
  if (e.type === "screen") {
    const I = ICON[e.screen];
    return (
      <>
        <I className="size-4 text-muted-foreground" />
        <span className="text-[14px] text-heading">{e.label}</span>
      </>
    );
  }
  if (e.type === "build")
    return (
      <>
        <Thumb name={e.weapon} contain />
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="truncate text-[14px] font-medium text-heading">{e.name}</span>
          <span className="truncate text-[12px] text-muted-foreground">{e.weapon}</span>
        </span>
        <span className="cap text-[11px] text-faint">build</span>
      </>
    );
  if (e.type === "rule")
    return (
      <>
        <BookOpen className="size-4 text-muted-foreground" />
        <span className="flex-1 truncate font-mono text-[12px] text-heading">{e.id}</span>
        <RuleBadge status={e.status} />
      </>
    );
  const contain = e.kind !== "mod";
  return (
    <>
      <Thumb name={e.name} contain={contain} />
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="truncate text-[14px] font-medium text-heading">{e.name}</span>
        <span className="truncate text-[12px] text-muted-foreground">{e.info}</span>
      </span>
      <span className="cap text-[11px] text-faint">{e.kind}</span>
    </>
  );
}

function Preview({ e }: { e: Entry }) {
  if (e.type === "item" && (e.kind === "mod" || e.kind === "arcane")) return <ModPreview name={e.name} />;
  if (e.type === "item") return <ItemPreview name={e.name} kind={e.kind} info={e.info} id={e.id} />;
  if (e.type === "build") return <ItemPreview name={e.weapon} kind="saved build" info={e.name} />;
  if (e.type === "rule")
    return (
      <div className="flex flex-col gap-3">
        <span className="cap text-[11px] text-faint">Mechanics rule</span>
        <span className="font-mono text-[15px] text-heading">{e.id}</span>
        <div>
          <RuleBadge status={e.status} />
        </div>
        <p className="leading-relaxed text-[#e6e8ee]">{e.statement}</p>
      </div>
    );
  return <p className="text-muted-foreground">Press ↵ to open {e.label}.</p>;
}

function ItemPreview({ name, kind, info, id }: { name: string; kind: string; info: string; id?: string }) {
  const art = useArt(name);
  return (
    <div className="flex flex-col gap-4">
      <div className="ch flex h-48 items-center justify-center bg-secondary">
        {art ? (
          <img src={art} alt="" className="max-h-44 max-w-[90%] object-contain" />
        ) : (
          <span className="cap text-[12px] text-faint">no picture on the wiki</span>
        )}
      </div>
      <span className="cap text-[11px] text-faint">{kind}</span>
      <span className="cap text-[26px] leading-none font-bold text-heading">{name}</span>
      <span className="text-muted-foreground">{info}</span>
      {id && <span className="num mt-2 text-[10px] break-all text-faint">{id}</span>}
    </div>
  );
}

function ModPreview({ name }: { name: string }) {
  const [c, setC] = useState<Json | null>(null);
  const art = useArt(name);
  useEffect(() => {
    let live = true;
    setC(null);
    api.preview(name).then((v) => live && setC(v)).catch(() => {});
    return () => {
      live = false;
    };
  }, [name]);
  const r = rarity(c?.rarity);
  return (
    <div className="flex flex-col gap-4">
      <div className="flex items-start gap-5">
        <div className="ch w-[150px] shrink-0 p-[2px]" style={{ background: r.frame }}>
          <div className="ch flex flex-col bg-[#12151c]">
            <div className="flex h-[120px] items-center justify-center overflow-hidden bg-secondary">
              {art && (
                <img
                  src={art}
                  alt=""
                  className={c?.arcane ? "max-h-full max-w-full object-contain" : "size-full object-cover"}
                />
              )}
            </div>
            {c && (
              <div className="px-2.5 py-2">
                <Pips rank={c.max_rank} max={c.max_rank} color={r.frame} />
              </div>
            )}
          </div>
        </div>
        <div className="flex min-w-0 flex-col gap-2">
          <span className="cap flex items-center gap-1.5 text-[11px]" style={{ color: r.frame }}>
            {r.label}
            {c && !c.arcane && (
              <>
                · <Polarity p={c.polarity} /> {c.polarity} · drain {c.drain}
              </>
            )}
            {c?.arcane && <> · arcane · {c.arcane}</>}
          </span>
          <span className="cap text-[26px] leading-none font-bold text-heading">{name}</span>
          <span className="text-[14px] leading-relaxed whitespace-pre-line text-[#e6e8ee]">{c?.text}</span>
        </div>
      </div>
      {c && (
        <>
          <div className="grid grid-cols-3 gap-3 border-t border-border pt-3.5">
            <Fig label="Max rank" value={c.max_rank} />
            <Fig label="Fits" value={c.fits ?? "—"} />
            <Fig label="In builds" value={c.used_by?.length ?? 0} />
          </div>
          {c.used_by?.length > 0 && (
            <div className="flex flex-col gap-1.5">
              <span className="cap text-[11px] text-faint">Used by</span>
              <div className="flex flex-wrap gap-1.5">
                {c.used_by.map((b: string) => (
                  <Tag key={b} className="text-[12px] normal-case">
                    {b}
                  </Tag>
                ))}
              </div>
            </div>
          )}
          {c.set?.bonus?.length > 0 && (
            <div className="flex flex-col gap-1">
              <span className="cap text-[11px] text-faint">Set bonus</span>
              {c.set.bonus.map((b: string, i: number) => (
                <span key={i} className="text-[12px] text-muted-foreground">
                  {i + 1}: {b}
                </span>
              ))}
            </div>
          )}
          <span className="num text-[10px] text-faint">Public Export · wiki data modules</span>
        </>
      )}
    </div>
  );
}

function Fig({ label, value }: { label: string; value: ReactNode }) {
  return (
    <div className="flex flex-col gap-0.5">
      <span className="cap text-[11px] text-faint">{label}</span>
      <span className="num text-[15px] text-heading">{value}</span>
    </div>
  );
}

// "WARFRAME / WARFRAME" -> "WARFRAME": drop repeated parts of an item's info line.
function tidy(info: string | undefined): string {
  const parts = (info ?? "").split(" / ");
  return parts.filter((p, i) => parts.findIndex((q) => q.toLowerCase() === p.toLowerCase()) === i).join(" / ");
}
