// M12 report sections: what enemies did to the player (`incoming`), the
// per-run ability numbers (`frame.abilities`) and the companion's part
// (`companion`). Every Spread shows its median with the 10–90% range.
import type { Json, Spread } from "@/lib/api";
import { Bar, Empty, Section, SpreadText, Stat, elementColor } from "@/components/bits";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { num, pct, secs } from "@/lib/format";

type Fmt = (v: number) => string;

const range = (s: Spread, fmt: Fmt = num) => `${fmt(s.p10)} – ${fmt(s.p90)}`;

/** A stat tile for a Spread: median, with the 10–90% range under it. */
function SpreadStat({ label, s, fmt = num, note, tone }: {
  label: string;
  s?: Spread | null;
  fmt?: Fmt;
  note?: string;
  tone?: string;
}) {
  if (!s) return null;
  return <Stat label={label} value={fmt(s.median)} sub={note ? `${range(s, fmt)} · ${note}` : range(s, fmt)} tone={tone} />;
}

/** "spores_infected_peak" → "spores infected peak". */
const words = (k: string) => k.replace(/_/g, " ");

/** Times read better as seconds: `_at`, `_seconds`, `time_`. */
const isTime = (k: string) => k.endsWith("_at") || k.includes("seconds") || k.startsWith("time_");

// ------------------------------------------------------------------ incoming

/** Enemy fire and status on the player, named like the Simulacrum readings. */
export function Incoming({ inc }: { inc: Json }) {
  const procs = Object.keys(inc.procs ?? {}).sort((a, b) => (inc.procs[b]?.median ?? 0) - (inc.procs[a]?.median ?? 0));
  const model = Object.entries(inc.model_shots_10s ?? {}) as [string, number][];
  return (
    <Section
      title="Incoming · what enemies did to you"
      right={<span className="text-[11px] text-faint">rates per 10 s count from spawn to fight end or being downed</span>}
    >
      <div className="grid grid-cols-3 gap-2 xl:grid-cols-6">
        <SpreadStat label="Shots per enemy / 10 s" s={inc.shots_per_enemy_10s} />
        <SpreadStat label="Bursts per enemy / 10 s" s={inc.bursts_per_enemy_10s} />
        <SpreadStat label="Hits on you / 10 s" s={inc.hits_per_10s} />
        <SpreadStat label="Hit share" s={inc.hit_share} fmt={pct} note="of pellets fired" />
        <SpreadStat label="Damage per hit" s={inc.damage_per_hit} note="OG + shield + health" />
        {inc.time_to_down ? (
          <SpreadStat
            label="Time to down"
            s={inc.time_to_down}
            fmt={secs}
            note={`downed in ${pct(inc.downed_share)}`}
            tone={inc.downed_share > 0.05 ? "text-[#f2b56a]" : undefined}
          />
        ) : (
          <Stat label="Time to down" value="—" sub="never downed" tone="text-[#86dda9]" />
        )}
      </div>
      <div className="mt-2 grid grid-cols-3 gap-2 xl:grid-cols-6">
        <SpreadStat label="Shooter distance" s={inc.shot_distance} fmt={(v) => `${num(v)} m`} />
        <SpreadStat label="Enemy reloads" s={inc.reloads} />
        <SpreadStat label="Cover pauses" s={inc.cover_pauses} />
        <SpreadStat label="Status damage share" s={inc.status_damage_share} fmt={pct} note="of damage taken" />
        <SpreadStat label="Energy drained" s={inc.energy_drained} />
      </div>
      <div className="mt-3 grid grid-cols-1 gap-4 xl:grid-cols-2">
        <div>
          <div className="cap mb-1 text-[11px] text-faint">Procs on you, by type</div>
          {procs.length === 0 ? (
            <p className="text-[12px] text-muted-foreground">No status procs landed.</p>
          ) : (
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>Type</TableHead>
                  <TableHead className="text-right">Per run</TableHead>
                  <TableHead className="text-right">Per 10 s</TableHead>
                  <TableHead className="text-right">Tick damage</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {procs.map((k) => (
                  <TableRow key={k}>
                    <TableCell style={{ color: elementColor(k) }}>{k}</TableCell>
                    <TableCell className="text-right">
                      <SpreadText s={inc.procs[k]} />
                    </TableCell>
                    <TableCell className="text-right">
                      <SpreadText s={inc.procs_per_10s?.[k]} />
                    </TableCell>
                    <TableCell className="text-right">
                      <SpreadText s={inc.status_damage?.[k]} />
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </div>
        {model.length > 0 && (
          <div>
            <div className="cap mb-1 text-[11px] text-faint">Fire model · one enemy, 10 s in the open</div>
            <Table>
              <TableBody>
                {model.map(([k, v]) => (
                  <TableRow key={k}>
                    <TableCell>{k}</TableCell>
                    <TableCell className="num text-right">{num(v)} shots</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
            <p className="mt-1 text-[11px] text-muted-foreground">
              From its first shot, average pauses, no line-of-sight breaks: a ceiling for the fight's rate above.
            </p>
          </div>
        )}
      </div>
    </Section>
  );
}

// ----------------------------------------------------------------- abilities

/** Per-run ability numbers by plain name (`frame.abilities`). */
export function Abilities({ abilities }: { abilities: Record<string, Spread> }) {
  const rows = Object.entries(abilities);
  return (
    <Section
      title="Ability numbers · per run"
      right={<span className="text-[11px] text-faint">times over the runs that reached them</span>}
    >
      {rows.length === 0 ? (
        <Empty>No ability numbers</Empty>
      ) : (
        <Table>
          <TableBody>
            {rows.map(([k, s]) => (
              <TableRow key={k}>
                <TableCell>
                  {words(k)}
                  <div className="num text-[10.5px] text-faint">fight.frame.abilities.{k}</div>
                </TableCell>
                <TableCell className="text-right">
                  <SpreadText s={s} fmt={isTime(k) ? secs : num} />
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
    </Section>
  );
}

// ----------------------------------------------------------------- companion

/** The companion's part: attack rate, damage, kills, and the fire it took. */
export function Companion({ c, name }: { c: Json; name?: string }) {
  const precepts = Object.entries(c.precepts ?? {}) as [string, Spread][];
  return (
    <Section title={`Companion${name ? ` · ${name}` : ""}`}>
      <div className="grid grid-cols-2 gap-2 xl:grid-cols-4">
        <SpreadStat label="Attacks / 10 s" s={c.attacks_per_10s} note={`${num(c.attacks?.median)} per run`} />
        <div className="ch flex flex-col gap-1 border-t-2 border-t-input bg-card px-3.5 py-3">
          <div className="cap text-[12px] text-muted-foreground">Damage share</div>
          <div className="num text-[22px] leading-7 text-heading">{pct(c.share?.median, 1)}</div>
          <Bar value={c.share?.median ?? 0} />
          <div className="num text-[11px] text-muted-foreground">{c.share ? range(c.share, (v) => pct(v, 1)) : ""}</div>
        </div>
        <SpreadStat label="Kills" s={c.kills} />
        <SpreadStat label="Procs applied" s={c.procs} />
      </div>
      <div className="mt-2 grid grid-cols-2 gap-2 xl:grid-cols-4">
        <SpreadStat label="Hits taken" s={c.hits_taken} note={c.damage_taken ? `${num(c.damage_taken.median)} dmg` : undefined} />
        <SpreadStat
          label="Downs"
          s={c.downs}
          tone={(c.downs?.median ?? 0) > 0 ? "text-[#f2b56a]" : undefined}
        />
        <SpreadStat
          label="Time downed"
          s={c.time_downed}
          fmt={secs}
          note={c.downed_share ? `${pct(c.downed_share.median)} of the fight` : undefined}
        />
        <SpreadStat label="Retargets" s={c.retargets} />
      </div>
      <Table className="mt-3">
        <TableBody>
          <Row label="Damage, precepts included" s={c.damage} />
          <Row label="Precepts' share of its damage" s={c.precept_damage} fmt={pct} />
          {(c.decoy_hits?.p90 ?? 0) > 0 && <Row label="Hits the decoy took" s={c.decoy_hits} />}
          {(c.attacks_stopped?.p90 ?? 0) > 0 && <Row label="Enemy attacks stopped" s={c.attacks_stopped} />}
        </TableBody>
      </Table>
      {precepts.length > 0 && (
        <>
          <div className="cap mt-3 mb-1 text-[11px] text-faint">Precept uses per run</div>
          <Table>
            <TableBody>
              {precepts.map(([k, s]) => (
                <Row key={k} label={k} s={s} />
              ))}
            </TableBody>
          </Table>
        </>
      )}
    </Section>
  );
}

function Row({ label, s, fmt = num }: { label: string; s?: Spread; fmt?: Fmt }) {
  if (!s) return null;
  return (
    <TableRow>
      <TableCell>{label}</TableCell>
      <TableCell className="text-right">
        <SpreadText s={s} fmt={fmt} />
      </TableCell>
    </TableRow>
  );
}
