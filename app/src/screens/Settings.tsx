// How you play and what you fight by default. Claude's tools use these when
// a request leaves the value out, and say so in the result (from_settings).
import { useEffect, useMemo, useState } from "react";
import { api, usePoll, type Json, type MeasuredValue } from "@/lib/api";
import { ErrorBox, PageHeader, RuleBadge, Section, Tag } from "@/components/bits";
import { Chip, ConfirmButton, Row } from "@/components/kit";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Button } from "@/components/ui/button";
import { when } from "@/lib/format";
import { cn } from "@/lib/utils";
import { toast } from "sonner";

type Unit = "share" | "s" | "/s" | "bool" | "°";
const FIELDS: { key: string; label: string; unit?: Unit; help?: string }[] = [
  { key: "accuracy", label: "Shots that hit (≤ 15 m)", unit: "share" },
  { key: "headshot_rate", label: "Hits on the head", unit: "share" },
  { key: "retarget_delay", label: "Kill to next first shot", unit: "s" },
  { key: "downtime", label: "Time not shooting", unit: "share" },
  { key: "max_semi_rate", label: "Fastest semi-auto trigger", unit: "/s" },
  { key: "manual_reload", label: "Reload before empty", unit: "bool" },
  { key: "ammo_pickup_chance", label: "Kills that give ammo you pick up", unit: "share" },
  { key: "aiming", label: "Aiming down sights", unit: "bool" },
  {
    key: "energy_per_s",
    label: "Outside energy income",
    unit: "/s",
    help:
      "Energy from orbs, Zenurik, pads and allies. Off (0) in casual and good, as in the Simulacrum, which drops no " +
      "orbs. Set about 3/s to compare with real missions; mods like Energy Siphon add on top.",
  },
  { key: "growth_hit_rate", label: "Shots that hit a crystal growth", unit: "share" },
  {
    key: "player_movement",
    label: "Time you spend moving fast",
    unit: "share",
    help:
      "Share of the time you sprint, slide, jump or wall-run, which spoils enemy aim. 0 for standing-still " +
      "Simulacrum tests.",
  },
  {
    key: "enemy_ai",
    label: "Enemy AI",
    unit: "bool",
    help:
      "On: enemies fire in bursts, pause, take cover, move and aim by range. Off: steady fire at the weapon's " +
      "rate and no movement (\"frozen\" in the test guide), for checking defences. Leave on to compare with the game.",
  },
  { key: "incoming_hit_rate", label: "Scale on enemy hit chance", unit: "share", help: "With AI on: 100% is the aim model as is." },
  { key: "enemy_fire_share", label: "Enemy bursts that go ahead", unit: "share", help: "With AI on: 100% means every burst." },
  { key: "melee_arc", label: "Melee swing arc", unit: "°" },
];
const PRESETS = ["casual", "good", "perfect"] as const;

const show = (v: Json, unit?: string) =>
  typeof v === "boolean" ? (v ? "yes" : "no") : unit === "share" ? `${Math.round(v * 1000) / 10}%` : `${v}${unit === "s" ? " s" : unit === "/s" ? "/s" : unit === "°" ? "°" : ""}`;

export function Settings() {
  const d = usePoll(api.settings, 0);
  const m = usePoll(api.measured, 0);
  const v = d.data;
  const save = async (key: string, value: Json, msg: string) => {
    try {
      await api.setSetting(key, value);
      toast.success(msg);
      d.reload();
    } catch (e) {
      toast.error(String(e));
    }
  };
  return (
    <div className="flex h-full flex-col">
      <PageHeader title="Settings">
        <span className="text-muted-foreground">Claude's tools use these when a request leaves them out</span>
      </PageHeader>
      <ScrollArea className="min-h-0 flex-1">
        <div className="flex flex-col gap-4 p-6">
          <ErrorBox error={d.error} />
          {v && (
            <>
              <RealismCard v={v} save={save} measured={m.data} />
              <MeasuredCard measured={m.data} error={m.error} reload={m.reload} />
              <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
                <SurvivalCard v={v} save={save} />
                <ArtCard v={v} reload={d.reload} />
              </div>
              <ScenariosCard v={v} save={save} />
            </>
          )}
        </div>
      </ScrollArea>
    </div>
  );
}

type Save = (key: string, value: Json, msg: string) => Promise<void>;

function RealismCard({ v, save, measured }: { v: Json; save: Save; measured: Record<string, MeasuredValue> | null }) {
  const stored = v.realism;
  const initial = useMemo(() => {
    if (stored == null) return { preset: "good", over: {} as Record<string, Json> };
    if (typeof stored === "string") return { preset: stored, over: {} };
    const { preset, ...over } = stored;
    return { preset: preset ?? "good", over };
  }, [stored]);
  const [preset, setPreset] = useState<string>(initial.preset);
  const [over, setOver] = useState<Record<string, Json>>(initial.over);
  useEffect(() => {
    setPreset(initial.preset);
    setOver(initial.over);
  }, [initial]);

  const base = v.presets?.[preset] ?? {};
  const value = (k: string) => (k in over ? over[k] : base[k]);
  const dirty = JSON.stringify({ preset, ...over }) !== JSON.stringify(stored == null ? { preset: "good" } : typeof stored === "string" ? { preset: stored } : stored);

  return (
    <Section
      title="How you play (realism)"
      right={
        <div className="flex items-center gap-2">
          {stored == null ? <Tag>built-in: good</Tag> : <Tag tone="brass">set</Tag>}
          {(v.realism_rules ?? [])
            .filter((r: Json) => r.id === "realism.presets")
            .map((r: Json) => (
              <RuleBadge key={r.id} status={r.status} />
            ))}
        </div>
      }
    >
      <div className="mb-3 flex items-center gap-2">
        {PRESETS.map((p) => (
          <Chip key={p} on={preset === p} onClick={() => setPreset(p)}>
            {p}
          </Chip>
        ))}
        <span className="ml-2 text-[12px] text-faint">
          The presets are estimates (assumed) until Simulacrum tests measure them. Change any value on its own. A
          measured value replaces the preset's estimate unless you set the field here.
        </span>
      </div>
      <table className="w-full text-[13px]">
        <thead>
          <tr className="cap text-left text-[11px] text-faint">
            <th className="py-1.5 pr-3 font-semibold">Setting</th>
            {PRESETS.map((p) => (
              <th key={p} className={cn("py-1.5 pr-3 font-semibold", p === preset && "text-primary")}>
                {p}
              </th>
            ))}
            <th className="w-48 py-1.5 pr-3 font-semibold">In use</th>
          </tr>
        </thead>
        <tbody>
          {FIELDS.map((f) => {
            const cur = value(f.key);
            const changed = f.key in over;
            return (
              <tr key={f.key} className="border-t border-sidebar-border">
                <td className="py-1.5 pr-3">
                  <div className="flex items-center gap-2">
                    {f.label}
                    {measured?.[f.key] && (
                      <span title={measured[f.key].note}>
                        <Tag tone="measured">measured {show(measured[f.key].value, f.unit)}</Tag>
                      </span>
                    )}
                  </div>
                  <div className="num text-[10.5px] text-faint">{f.key}</div>
                  {f.help && <div className="max-w-md text-[11.5px] leading-snug text-muted-foreground">{f.help}</div>}
                </td>
                {PRESETS.map((p) => (
                  <td key={p} className={cn("num py-1.5 pr-3", p === preset ? "text-heading" : "text-faint")}>
                    {show(v.presets?.[p]?.[f.key], f.unit)}
                  </td>
                ))}
                <td className="py-1.5 pr-3">
                  {f.unit === "bool" ? (
                    <button
                      onClick={() => setOver({ ...over, [f.key]: !cur })}
                      className={cn(
                        "chs cap h-8 w-20 cursor-pointer border text-[12px] font-semibold",
                        cur ? "border-primary/60 text-primary" : "border-input text-muted-foreground",
                      )}
                    >
                      {cur ? "yes" : "no"}
                    </button>
                  ) : (
                    <div className="flex items-center gap-1.5">
                      <Input
                        className={cn("num h-8 w-24", changed && "border-primary/60 text-primary")}
                        value={typeof cur === "number" && f.unit === "share" ? String(Math.round(cur * 1000) / 10) : String(cur ?? "")}
                        onChange={(e) => {
                          const n = Number(e.target.value);
                          const ok = e.target.value !== "" && !Number.isNaN(n);
                          setOver({ ...over, [f.key]: ok ? (f.unit === "share" ? n / 100 : n) : e.target.value });
                        }}
                      />
                      <span className="w-6 text-[12px] text-faint">{f.unit === "share" ? "%" : f.unit === "s" ? "s" : f.unit === "°" ? "°" : "/s"}</span>
                      {changed && (
                        <button
                          className="cursor-pointer text-[11px] text-faint hover:text-foreground"
                          onClick={() => {
                            const { [f.key]: _, ...rest } = over;
                            setOver(rest);
                          }}
                        >
                          preset
                        </button>
                      )}
                    </div>
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <div className="mt-3 flex items-center gap-2">
        <Button
          size="sm"
          disabled={!dirty}
          onClick={() => {
            const bad = Object.entries(over).find(([, x]) => typeof x === "string");
            if (bad) return toast.error(`${bad[0]}: not a number`);
            const value = Object.keys(over).length ? { preset, ...over } : preset;
            save("realism", value, "Realism saved");
          }}
        >
          Save realism
        </Button>
        {stored != null && (
          <Button size="sm" variant="outline" onClick={() => save("realism", null, "Realism back to the built-in preset")}>
            Use built-in (good)
          </Button>
        )}
      </div>
    </Section>
  );
}

function SurvivalCard({ v, save }: { v: Json; save: Save }) {
  const cur = v.survival_target ?? v.survival_default;
  const [x, setX] = useState(String(Math.round(cur * 100)));
  useEffect(() => setX(String(Math.round(cur * 100))), [cur]);
  return (
    <Section title="Survival target" right={v.survival_target == null ? <Tag>built-in</Tag> : <Tag tone="brass">set</Tag>}>
      <p className="mb-3 text-[13px] text-muted-foreground">
        With a Warframe in the build, the optimizer ranks builds that keep you alive in this share of runs above every
        build that doesn't.
      </p>
      <div className="flex items-center gap-2">
        <Input className="num h-9 w-24" value={x} onChange={(e) => setX(e.target.value)} />
        <span className="text-muted-foreground">% of runs</span>
        <Button
          size="sm"
          onClick={() => {
            const n = Number(x);
            if (Number.isNaN(n) || n < 0 || n > 100) return toast.error("a share from 0 to 100%");
            save("survival_target", n / 100, `Survival target ${n}%`);
          }}
        >
          Save
        </Button>
        {v.survival_target != null && (
          <Button size="sm" variant="outline" onClick={() => save("survival_target", null, "Survival target back to 95%")}>
            Built-in 95%
          </Button>
        )}
      </div>
      <p className="mt-2 text-[12px] text-faint">0 turns the filter off. A request can still give its own min_survival.</p>
    </Section>
  );
}

function ArtCard({ v, reload }: { v: Json; reload: () => void }) {
  const a = v.art ?? {};
  return (
    <Section title="Pictures from the wiki">
      <Row label="Cached">
        <span className="num">
          {a.files} files · {(a.bytes / 1024 / 1024).toFixed(1)} MB
        </span>
      </Row>
      <Row label="Folder">
        <span className="num text-[12px] break-all text-muted-foreground">{a.dir}</span>
      </Row>
      <div className="mt-3">
        <ConfirmButton
          label="Clear cache"
          title="Clear the picture cache?"
          body="Deletes the downloaded pictures. Each one downloads again from the wiki the next time it is shown."
          confirm="Clear"
          disabled={!a.files}
          onConfirm={async () => {
            const r = await api.clearArt();
            toast.success(`${r.removed} pictures removed`);
            reload();
          }}
        />
      </div>
    </Section>
  );
}

const EXAMPLE = `{
  "kind": "room",
  "level": 200,
  "steel_path": true,
  "enemies": [{ "unit": "Heavy Gunner", "count": 15 }]
}`;

function ScenariosCard({ v, save }: { v: Json; save: Save }) {
  const list: Json[] = v.scenarios ?? [];
  const [name, setName] = useState("");
  const [text, setText] = useState(EXAMPLE);
  const edit = (s: Json) => {
    setName(s.name ?? s.key);
    const { name: _, ...rest } = s.scenario;
    setText(JSON.stringify(rest, null, 2));
  };
  return (
    <Section
      title="Saved scenarios"
      right={<span className="text-[12px] text-faint">Claude can pass a name wherever a scenario goes</span>}
    >
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1fr_420px]">
        <div className="flex flex-col">
          {list.length === 0 && <span className="text-[13px] text-faint">None yet.</span>}
          {list.map((s) => (
            <div key={s.key} className="flex items-center gap-3 border-b border-sidebar-border py-2 last:border-0">
              <button onClick={() => edit(s)} className="flex-1 cursor-pointer text-left">
                <div className="cap text-[15px] font-semibold text-heading">{s.name ?? s.key}</div>
                <div className="num text-[11.5px] text-muted-foreground">{scenarioLine(s.scenario)}</div>
              </button>
              <span className="num text-[11px] text-faint">{when(s.updated_at)}</span>
              <ConfirmButton
                label="Delete"
                title={`Delete "${s.name ?? s.key}"?`}
                body="Requests that name this scenario will fail until it is saved again."
                confirm="Delete"
                onConfirm={() => save(`scenario:${s.key}`, null, "Scenario deleted")}
              />
            </div>
          ))}
        </div>
        <div className="flex flex-col gap-2">
          <Input placeholder="Name, e.g. L200 SP room" value={name} onChange={(e) => setName(e.target.value)} />
          <Textarea className="num min-h-44 text-[12px]" value={text} onChange={(e) => setText(e.target.value)} />
          <Button
            size="sm"
            disabled={!name.trim()}
            onClick={() => {
              let sc: Json;
              try {
                sc = JSON.parse(text);
              } catch (e) {
                return toast.error(`JSON: ${e}`);
              }
              save(`scenario:${name.trim()}`, { ...sc, name: name.trim() }, `Scenario "${name.trim()}" saved`);
            }}
          >
            Save scenario
          </Button>
        </div>
      </div>
    </Section>
  );
}

function scenarioLine(s: Json): string {
  const parts = [s.kind ?? "single_target", s.level != null ? `level ${s.level}` : null, s.steel_path ? "Steel Path" : null];
  if (Array.isArray(s.enemies)) parts.push(s.enemies.map((e: Json) => `${e.count ?? 1}× ${e.unit}`).join(", "));
  return parts.filter(Boolean).join(" · ");
}

/** Realism values measured in the Simulacrum: every fight uses them in place of the preset's estimate. */
function MeasuredCard({ measured, error, reload }: {
  measured: Record<string, MeasuredValue> | null;
  error: string | null;
  reload: () => void;
}) {
  const rows = Object.entries(measured ?? {});
  const [field, setField] = useState(FIELDS[FIELDS.length - 1].key);
  const [val, setVal] = useState<Json>("");
  const [note, setNote] = useState("");
  const [test, setTest] = useState("");
  const [busy, setBusy] = useState(false);
  const f = FIELDS.find((x) => x.key === field);
  const unitText = f?.unit === "share" ? "%" : f?.unit === "s" ? "s" : f?.unit === "°" ? "°" : f?.unit === "/s" ? "/s" : "";

  const edit = (k: string, m: MeasuredValue) => {
    const u = FIELDS.find((x) => x.key === k)?.unit;
    setField(k);
    setVal(typeof m.value === "number" && u === "share" ? String(Math.round(m.value * 1000) / 10) : m.value);
    setNote(m.note);
    setTest(m.test != null ? String(m.test) : "");
  };

  const store = async () => {
    let value: Json = val;
    if (f?.unit !== "bool") {
      const n = Number(String(val).trim());
      if (String(val).trim() === "" || Number.isNaN(n)) return toast.error(`${field}: give a number`);
      value = f?.unit === "share" ? n / 100 : n;
    } else {
      value = val === true;
    }
    if (!note.trim()) return toast.error("Give a note: what was measured, the game patch, and how many tries");
    const t = test.trim() ? Number(test) : null;
    if (t != null && Number.isNaN(t)) return toast.error("The test id is a number");
    setBusy(true);
    try {
      await api.setMeasured(field, value, note.trim(), t);
      toast.success(`Measured ${field} stored`);
      setNote("");
      setTest("");
      reload();
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Section
      title="Measured values"
      right={<span className="text-[12px] text-faint">from Simulacrum tests · the MCP tools and the CLI use them too</span>}
    >
      <ErrorBox error={error} />
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1fr_420px]">
        <div className="flex flex-col">
          {rows.length === 0 && (
            <span className="text-[13px] text-faint">
              None yet. Every realism field still uses its preset's estimate (assumed).
            </span>
          )}
          {rows.map(([k, m]) => {
            const u = FIELDS.find((x) => x.key === k);
            return (
              <div key={k} className="flex items-start gap-3 border-b border-sidebar-border py-2 last:border-0">
                <button onClick={() => edit(k, m)} className="min-w-0 flex-1 cursor-pointer text-left">
                  <div className="flex items-baseline gap-2">
                    <span className="text-heading">{u?.label ?? k}</span>
                    <span className="num text-[15px] text-[#86dda9]">{show(m.value, u?.unit)}</span>
                    {m.test != null && <span className="num text-[11px] text-faint">test #{m.test}</span>}
                  </div>
                  <div className="num text-[10.5px] text-faint">{k}</div>
                  <div className="text-[12px] text-muted-foreground">{m.note}</div>
                </button>
                <ConfirmButton
                  label="Remove"
                  title={`Forget the measured ${k}?`}
                  body="Fights go back to the preset's estimate for this field. The test that measured it stays recorded."
                  confirm="Remove"
                  onConfirm={async () => {
                    await api.removeMeasured(k);
                    toast.success(`${k} back to the preset's estimate`);
                    reload();
                  }}
                />
              </div>
            );
          })}
        </div>
        <div className="flex flex-col gap-2">
          <div className="flex items-center gap-2">
            <select
              className="chs h-9 flex-1 border border-input bg-card px-2 text-[13px]"
              value={field}
              onChange={(e) => {
                setField(e.target.value);
                setVal(FIELDS.find((x) => x.key === e.target.value)?.unit === "bool" ? false : "");
              }}
            >
              {FIELDS.map((x) => (
                <option key={x.key} value={x.key}>
                  {x.label} ({x.key})
                </option>
              ))}
            </select>
            {f?.unit === "bool" ? (
              <button
                onClick={() => setVal(val !== true)}
                className={cn(
                  "chs cap h-9 w-20 cursor-pointer border text-[12px] font-semibold",
                  val === true ? "border-primary/60 text-primary" : "border-input text-muted-foreground",
                )}
              >
                {val === true ? "yes" : "no"}
              </button>
            ) : (
              <>
                <Input className="num h-9 w-24" value={String(val ?? "")} onChange={(e) => setVal(e.target.value)} />
                <span className="w-6 text-[12px] text-faint">{unitText}</span>
              </>
            )}
          </div>
          <Textarea
            className="min-h-16 text-[12.5px]"
            placeholder="What was measured, the game patch, how many tries (e.g. Nikana Prime, 10 swings, 12 frozen Lancers, patch 40.1)"
            value={note}
            onChange={(e) => setNote(e.target.value)}
          />
          <div className="flex items-center gap-2">
            <Input className="num h-9 w-32" placeholder="test # (optional)" value={test} onChange={(e) => setTest(e.target.value)} />
            <Button size="sm" disabled={busy} onClick={store}>
              {measured?.[field] ? "Update value" : "Store value"}
            </Button>
          </div>
        </div>
      </div>
    </Section>
  );
}
