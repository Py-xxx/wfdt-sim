// Calls into the Rust side (app/src-tauri/src/lib.rs). Shapes mirror the
// MCP tools' JSON, so they are typed loosely: screens read what they show.
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Json = any;

export interface Spread {
  median: number;
  p10: number;
  p90: number;
  mean?: number;
}

export interface JobRow {
  id: number;
  kind: string;
  status: string;
  stage: string | null;
  progress: number;
  error: string | null;
  created_at: string;
  started_at: string | null;
  finished_at: string | null;
  subject: string | null;
  has_result: boolean;
}

export interface SavedBuild {
  name: string;
  weapon: string;
  build: Json;
  notes: string | null;
  favorite: boolean;
  created_at: string;
  updated_at: string;
}

export interface RunRow {
  id: number;
  kind: string;
  seed: number | null;
  created_at: string;
  job_id: number | null;
  summary: Json;
  weapon: string | null;
  warframe: string | null;
  scenario: Json;
}

/** What plan_test takes: a rule, a build (saved name or JSON), or both. */
export interface PlanReq {
  rule?: string | null;
  build?: Json | null;
  target?: Json | null;
  /** A fight to simulate: the plan can then read `fight.*` numbers. */
  scenario?: Json | null;
  /** Observable keys or prefixes, e.g. "fight.incoming.". */
  observe?: string[] | null;
  /** How the player plays in that fight (preset name or object). */
  realism?: Json | null;
}

/** A realism value measured in the Simulacrum (wf_calib::measured). */
export interface MeasuredValue {
  value: Json;
  note: string;
  test?: number;
}

export const api = {
  status: () => invoke<Json>("status"),
  jobs: (limit = 100) => invoke<JobRow[]>("jobs", { limit }),
  job: (id: number) => invoke<Json>("job", { id }),
  builds: () => invoke<SavedBuild[]>("builds"),
  buildDetail: (build: Json) => invoke<Json>("build_detail", { build }),
  saveBuild: (name: string, build: Json, notes: string | null) =>
    invoke<Json>("save_build", { name, build, notes }),
  deleteBuild: (name: string) => invoke<Json>("delete_build", { name }),
  renameBuild: (name: string, newName: string) => invoke<Json>("rename_build", { name, newName }),
  favoriteBuild: (name: string, favorite: boolean) => invoke<Json>("favorite_build", { name, favorite }),
  runs: (kind?: string, limit = 200) => invoke<RunRow[]>("runs", { kind: kind ?? null, limit }),
  runReport: (id: number) => invoke<Json>("run_report", { id }),
  compare: (builds: Json[], scenario: Json, realism: Json | null, runs = 100) =>
    invoke<Json>("compare", { builds, scenario, realism, runs }),
  search: (query: string) => invoke<Json>("search", { query }),
  art: (name: string) => invoke<{ path: string; file: string; source: string } | null>("art", { name }),
  modBoard: (build: Json) => invoke<Json>("mod_board", { build }),
  synergies: (name: string | null, build: Json) => invoke<Json>("synergies", { name, build }),
  preview: (name: string) => invoke<Json>("preview", { name }),
  mechanics: () => invoke<Json>("mechanics"),
  mechanic: (id: string) => invoke<Json>("mechanic", { id }),
  resetRule: (id: string) => invoke<Json>("reset_rule", { id }),
  tests: () => invoke<Json>("tests"),
  test: (id: number) => invoke<Json>("test", { id }),
  planTest: (req: PlanReq) =>
    invoke<Json>("plan_test", {
      rule: req.rule ?? null,
      build: req.build ?? null,
      target: req.target ?? null,
      scenario: req.scenario ?? null,
      observe: req.observe ?? null,
      realism: req.realism ?? null,
    }),
  planIncomingTest: (build: Json, enemy: string, level: number) =>
    invoke<Json>("plan_incoming_test", { build, enemy, level }),
  recordTest: (test: number, observations: Json[]) => invoke<Json>("record_test", { test, observations }),
  measured: () => invoke<Record<string, MeasuredValue>>("measured"),
  setMeasured: (field: string, value: Json, note: string, test: number | null = null) =>
    invoke<Json>("measured_values", { field, value, note, test, remove: false }),
  removeMeasured: (field: string) => invoke<Json>("measured_values", { field, remove: true }),
  data: () => invoke<Json>("data"),
  conflicts: (kind: string | null, field: string | null, limit = 200) =>
    invoke<Json>("conflicts", { kind, field, limit }),
  settings: () => invoke<Json>("settings"),
  setSetting: (key: string, value: Json) => invoke<Json>("set_setting", { key, value }),
  clearArt: () => invoke<Json>("clear_art"),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
};

// Pictures: one request per name for the whole session.
const artCache = new Map<string, Promise<string | null>>();

/** The local URL of an item's picture (downloaded from the wiki once), or null. */
export function useArt(name: string | null | undefined): string | null {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    setUrl(null);
    if (!name) return;
    let p = artCache.get(name);
    if (!p) {
      p = api
        .art(name)
        .then((a) => (a ? convertFileSrc(a.path) : null))
        .catch(() => null);
      artCache.set(name, p);
    }
    let live = true;
    p.then((u) => live && setUrl(u));
    return () => {
      live = false;
    };
  }, [name]);
  return url;
}

/** Loads `fn` now and every `ms` (0: once); `key` changes reload it. */
export function usePoll<T>(fn: () => Promise<T>, ms: number, key: unknown = null) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const fnRef = useRef(fn);
  fnRef.current = fn;
  const load = useCallback(async () => {
    try {
      setData(await fnRef.current());
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);
  useEffect(() => {
    setLoading(true);
    load();
    if (!ms) return;
    const t = setInterval(load, ms);
    return () => clearInterval(t);
  }, [load, ms, key]);
  return { data, error, loading, reload: load };
}
