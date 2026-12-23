// "New Build": pick what kind of build you want from menus, and get a prompt
// to paste into any Claude Code session. Nothing runs here; the prompt tells
// Claude where the project, its data and its tools are.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Copy, Sparkles } from "lucide-react";
import { toast } from "sonner";
import { api, type Json } from "@/lib/api";
import {
  buildPrompt,
  contents,
  emptyRequest,
  energies,
  focuses,
  goals,
  missions,
  type BuildRequest,
} from "@/lib/buildPrompt";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { cn } from "@/lib/utils";

const STORE = "newBuildRequest";

function Field({ label, hint, children, wide }: { label: string; hint?: string; children: ReactNode; wide?: boolean }) {
  return (
    <label className={cn("flex flex-col gap-1", wide && "col-span-2")}>
      <span className="text-[11px] uppercase tracking-wide text-muted-foreground">{label}</span>
      {children}
      {hint && <span className="text-[11px] text-muted-foreground">{hint}</span>}
    </label>
  );
}

const selectCls = "h-8 border border-input bg-card px-2 text-[13px]";

function Pick<T extends string>({
  value,
  options,
  onChange,
}: {
  value: T;
  options: [T, string, ...unknown[]][];
  onChange: (v: T) => void;
}) {
  return (
    <select className={selectCls} value={value} onChange={(e) => onChange(e.target.value as T)}>
      {options.map(([v, label]) => (
        <option key={v} value={v}>
          {label}
        </option>
      ))}
    </select>
  );
}

/** A text box that suggests names of one kind from the database. */
function NameInput({
  kind,
  value,
  onChange,
  placeholder,
}: {
  kind: string;
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
}) {
  const [names, setNames] = useState<string[]>([]);
  const id = `names-${kind}-${placeholder ?? ""}`.replace(/\W/g, "");
  useEffect(() => {
    const q = value.trim();
    if (q.length < 2) return;
    const t = setTimeout(() => {
      api
        .search(q)
        .then((r: Json) => {
          const items = (r?.items ?? []) as { kind: string; name: string }[];
          setNames(items.filter((i) => i.kind === kind).map((i) => i.name));
        })
        .catch(() => setNames([]));
    }, 200);
    return () => clearTimeout(t);
  }, [kind, value]);
  return (
    <>
      <Input list={id} value={value} placeholder={placeholder} onChange={(e) => onChange(e.target.value)} />
      <datalist id={id}>
        {names.map((n) => (
          <option key={n} value={n} />
        ))}
      </datalist>
    </>
  );
}

export function NewBuildDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const [r, setR] = useState<BuildRequest>(() => {
    try {
      return { ...emptyRequest, ...JSON.parse(localStorage.getItem(STORE) ?? "{}") };
    } catch {
      return emptyRequest;
    }
  });
  const [db, setDb] = useState<string | null>(null);
  useEffect(() => {
    if (open) api.status().then((s: Json) => setDb(typeof s?.db === "string" ? s.db : null), () => setDb(null));
  }, [open]);
  useEffect(() => localStorage.setItem(STORE, JSON.stringify(r)), [r]);
  const set = <K extends keyof BuildRequest>(k: K) => (v: BuildRequest[K]) => setR((p) => ({ ...p, [k]: v }));
  // The project folder is the database's grandparent (…/data/wfsim.db).
  const repo = useMemo(() => {
    if (!db) return null;
    const parts = db.split(/[\\/]/);
    if (parts.length < 3 || parts[parts.length - 2] !== "data") return null;
    return parts.slice(0, -2).join(db.includes("\\") ? "\\" : "/");
  }, [db]);
  const prompt = useMemo(() => buildPrompt(r, repo, db), [r, repo, db]);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(prompt);
      toast.success("Prompt copied. Paste it into a Claude Code session.");
    } catch (e) {
      toast.error(String(e));
    }
  };
  const frame = r.goal !== "weapon";

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90vh] max-w-[1100px] overflow-hidden sm:max-w-[1100px]">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Sparkles className="size-4 text-primary" /> New build
          </DialogTitle>
          <DialogDescription>
            Pick what you want; copy the prompt into any Claude Code session. It tells Claude where the project, the
            data and the simulator tools are.
          </DialogDescription>
        </DialogHeader>
        <div className="grid min-h-0 grid-cols-[1fr_1fr] gap-5">
          <div className="grid max-h-[68vh] grid-cols-2 content-start gap-3 overflow-y-auto pr-2">
            <Field label="Build type">
              <Pick value={r.goal} options={goals} onChange={set("goal")} />
            </Field>
            <Field label="How it should perform" hint={focuses.find((f) => f[0] === r.focus)?.[2]}>
              <Pick value={r.focus} options={focuses} onChange={set("focus")} />
            </Field>
            {frame && (
              <>
                <Field label="Warframe" hint="Empty: Claude picks one">
                  <NameInput kind="warframe" value={r.warframe} onChange={set("warframe")} placeholder="e.g. Nova Prime" />
                </Field>
                <Field label="Abilities to cast" hint="Comma separated; empty: Claude decides">
                  <Input
                    value={r.casts}
                    placeholder="e.g. Null Star, Molecular Prime"
                    onChange={(e) => set("casts")(e.target.value)}
                  />
                </Field>
                <div className="col-span-2 flex gap-5 text-[13px]">
                  <label className="flex items-center gap-2">
                    <input
                      type="checkbox"
                      className="accent-[var(--primary)]"
                      checked={r.helminth}
                      onChange={(e) => set("helminth")(e.target.checked)}
                    />
                    Search the Helminth
                  </label>
                  <label className="flex items-center gap-2">
                    <input
                      type="checkbox"
                      className="accent-[var(--primary)]"
                      checked={r.shards}
                      onChange={(e) => set("shards")(e.target.checked)}
                    />
                    Archon Shards
                  </label>
                </div>
              </>
            )}
            <Field label="Primary">
              <NameInput kind="weapon" value={r.primary} onChange={set("primary")} placeholder="e.g. Exergis" />
            </Field>
            <Field label="Secondary">
              <NameInput kind="weapon" value={r.secondary} onChange={set("secondary")} placeholder="e.g. Furis Incarnon" />
            </Field>
            <Field label="Melee">
              <NameInput kind="weapon" value={r.melee} onChange={set("melee")} placeholder="optional" />
            </Field>
            <Field label="Weapons are">
              <Pick
                value={r.weaponPick}
                options={[
                  ["mine", "Mine, use them"],
                  ["compare", "Candidates, keep the best"],
                  ["claude", "Ideas, Claude may suggest others"],
                ]}
                onChange={set("weaponPick")}
              />
            </Field>
            <Field label="Weapon mods to keep" hint="Optional; the rest is optimized" wide>
              <Input
                value={r.weaponMods}
                placeholder="e.g. Primed Galvanized Shot, Galvanized Chamber"
                onChange={(e) => set("weaponMods")(e.target.value)}
              />
            </Field>
            <Field label="Companion" hint={r.goal === "loadout" ? "Empty: Claude compares a few" : "Optional"}>
              <NameInput kind="companion" value={r.companion} onChange={set("companion")} placeholder="e.g. Smeeta Kavat" />
            </Field>
            <Field label="Enemy faction">
              <Pick
                value={r.faction}
                options={[
                  ["Grineer", "Grineer"],
                  ["Corpus", "Corpus"],
                  ["Infested", "Infested"],
                  ["Murmur", "The Murmur"],
                  ["mixed", "Mixed"],
                ]}
                onChange={set("faction")}
              />
            </Field>
            <Field label="Content">
              <Pick value={r.content} options={contents} onChange={set("content")} />
            </Field>
            {r.content === "custom" ? (
              <Field label="Levels" hint="Under 100 means normal Star Chart">
                <Input value={r.levels} placeholder="e.g. 100, 150, 200" onChange={(e) => set("levels")(e.target.value)} />
              </Field>
            ) : (
              <div />
            )}
            <Field label="Mission type" hint={missions.find((m) => m[0] === r.mission)?.[2]}>
              <Pick value={r.mission} options={missions} onChange={set("mission")} />
            </Field>
            <Field label="Energy" hint={energies.find((e) => e[0] === r.energy)?.[2]}>
              <Pick value={r.energy} options={energies} onChange={set("energy")} />
            </Field>
            <Field label="How you play">
              <Pick
                value={r.realism}
                options={[
                  ["casual", "Casual"],
                  ["good", "Good (default)"],
                  ["perfect", "Perfect"],
                ]}
                onChange={set("realism")}
              />
            </Field>
            <Field label="Must survive (% of runs)">
              <Input
                type="number"
                min={0}
                max={100}
                value={r.minSurvival}
                onChange={(e) => set("minSurvival")(Math.max(0, Math.min(100, Number(e.target.value) || 0)))}
              />
            </Field>
            <Field label="Max Forma per item" hint="Empty: no limit">
              <Input value={r.maxForma} placeholder="e.g. 3" onChange={(e) => set("maxForma")(e.target.value)} />
            </Field>
            <Field label="Save as">
              <Input value={r.saveAs} placeholder="e.g. Nova SP scaling" onChange={(e) => set("saveAs")(e.target.value)} />
            </Field>
            <Field label="Never use" hint="Mods, arcanes or abilities, comma separated" wide>
              <Input value={r.exclude} placeholder="e.g. Umbral Vitality" onChange={(e) => set("exclude")(e.target.value)} />
            </Field>
            <Field label="Notes" wide>
              <Textarea
                rows={4}
                value={r.notes}
                placeholder="How you play it, what you don't like about your current build, anything Claude should know…"
                onChange={(e) => set("notes")(e.target.value)}
              />
            </Field>
            <div className="col-span-2">
              <Button size="sm" variant="ghost" onClick={() => setR(emptyRequest)}>
                Reset
              </Button>
            </div>
          </div>
          <div className="flex min-h-0 flex-col gap-2">
            <div className="flex items-center justify-between">
              <span className="text-[11px] uppercase tracking-wide text-muted-foreground">Prompt</span>
              <Button size="sm" onClick={copy}>
                <Copy /> Copy prompt
              </Button>
            </div>
            <pre className="max-h-[62vh] min-h-0 flex-1 overflow-auto whitespace-pre-wrap border border-input bg-[#0c0f14] p-3 font-mono text-[12px] leading-relaxed text-[#c9ced8]">
              {prompt}
            </pre>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
