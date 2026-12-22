// Cmd/Ctrl+K: jump to a screen, a saved build, a rule or a game item.
import { useEffect, useState } from "react";
import { BookOpen, Boxes, Crosshair, ListChecks, Package, Swords } from "lucide-react";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { api, type Json } from "@/lib/api";
import { useNav } from "@/lib/nav";
import { RuleBadge } from "@/components/bits";

export function Palette({ open, setOpen }: { open: boolean; setOpen: (v: boolean) => void }) {
  const { go } = useNav();
  const [q, setQ] = useState("");
  const [res, setRes] = useState<Json>({ builds: [], rules: [], items: [] });
  const [searched, setSearched] = useState("");
  const [detail, setDetail] = useState<Json | null>(null);

  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      if (e.key === "k" && (e.metaKey || e.ctrlKey)) {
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

  const pick = (f: () => void) => {
    f();
    setOpen(false);
    setQ("");
  };
  const screens = [
    { label: "Jobs", icon: ListChecks, screen: "jobs" as const },
    { label: "Builds", icon: Boxes, screen: "builds" as const },
    { label: "Results", icon: Crosshair, screen: "results" as const },
  ].filter((s) => s.label.toLowerCase().includes(q.toLowerCase()));

  return (
    <>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogHeader className="sr-only">
          <DialogTitle>Search</DialogTitle>
          <DialogDescription>Screens, saved builds, rules and game items</DialogDescription>
        </DialogHeader>
        <DialogContent className="overflow-hidden p-0 sm:max-w-xl" showCloseButton={false}>
          <Command shouldFilter={false} className="[&_[cmdk-group-heading]]:text-muted-foreground">
            <CommandInput value={q} onValueChange={setQ} placeholder="Builds, rules, weapons, mods, enemies…" />
            <CommandList className="max-h-[420px]">
              <CommandEmpty>{searched === q ? "Nothing found." : "Searching…"}</CommandEmpty>
              {screens.length > 0 && (
                <CommandGroup heading="Screens">
                  {screens.map((s) => (
                    <CommandItem key={s.screen} onSelect={() => pick(() => go({ screen: s.screen }))}>
                      <s.icon /> {s.label}
                    </CommandItem>
                  ))}
                </CommandGroup>
              )}
              {res.builds?.length > 0 && (
                <CommandGroup heading="Saved builds">
                  {res.builds.map((b: Json) => (
                    <CommandItem key={b.name} onSelect={() => pick(() => go({ screen: "builds", id: b.name }))}>
                      <Swords /> {b.name} <span className="ml-auto text-muted-foreground">{b.weapon}</span>
                    </CommandItem>
                  ))}
                </CommandGroup>
              )}
              {res.rules?.length > 0 && (
                <CommandGroup heading="Rules">
                  {res.rules.map((r: Json) => (
                    <CommandItem key={r.id} onSelect={() => pick(() => setDetail({ kind: "rule", ...r }))}>
                      <BookOpen /> <span className="font-mono">{r.id}</span>
                      <span className="ml-auto">
                        <RuleBadge status={r.status} />
                      </span>
                    </CommandItem>
                  ))}
                </CommandGroup>
              )}
              {res.items?.length > 0 && (
                <CommandGroup heading="Game items">
                  {res.items.map((it: Json) => (
                    <CommandItem key={it.kind + it.id} onSelect={() => pick(() => setDetail(it))}>
                      <Package /> {it.name}
                      <span className="ml-auto text-muted-foreground">
                        {it.kind} · {it.info}
                      </span>
                    </CommandItem>
                  ))}
                </CommandGroup>
              )}
            </CommandList>
          </Command>
        </DialogContent>
      </Dialog>
      <Dialog open={detail != null} onOpenChange={(v) => !v && setDetail(null)}>
        <DialogContent className="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle className="font-mono">{detail?.kind === "rule" ? detail.id : detail?.name}</DialogTitle>
            <DialogDescription>
              {detail?.kind === "rule" ? "Mechanics rule (the Mechanics screen comes in UI part 2)" : detail?.kind}
            </DialogDescription>
          </DialogHeader>
          {detail?.kind === "rule" ? (
            <div className="space-y-2">
              <RuleBadge status={detail.status} />
              <p className="leading-relaxed">{detail.statement}</p>
            </div>
          ) : (
            <div className="space-y-1 font-mono text-[12px] text-muted-foreground">
              <div>{detail?.info}</div>
              <div className="break-all">{detail?.id}</div>
            </div>
          )}
        </DialogContent>
      </Dialog>
    </>
  );
}
