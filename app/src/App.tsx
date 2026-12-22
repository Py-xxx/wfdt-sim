import { useState } from "react";
import { BookOpen, Boxes, Crosshair, Database, FlaskConical, ListChecks, Search, SlidersHorizontal } from "lucide-react";
import { Palette } from "@/components/palette";
import { NavContext, type Route, type Screen } from "@/lib/nav";
import { api, usePoll } from "@/lib/api";
import { cn } from "@/lib/utils";
import { Jobs } from "@/screens/Jobs";
import { Builds } from "@/screens/Builds";
import { Results } from "@/screens/Results";
import { Mechanics } from "@/screens/Mechanics";
import { Tests } from "@/screens/Tests";
import { Data } from "@/screens/Data";
import { Settings } from "@/screens/Settings";

const SCREENS: { screen: Screen; label: string; icon: typeof ListChecks; gap?: boolean }[] = [
  { screen: "jobs", label: "Jobs", icon: ListChecks },
  { screen: "builds", label: "Builds", icon: Boxes },
  { screen: "results", label: "Results", icon: Crosshair },
  { screen: "mechanics", label: "Mechanics", icon: BookOpen, gap: true },
  { screen: "tests", label: "Tests", icon: FlaskConical },
  { screen: "data", label: "Data", icon: Database },
  { screen: "settings", label: "Settings", icon: SlidersHorizontal, gap: true },
];

export default function App() {
  const [route, go] = useState<Route>({ screen: "jobs" });
  const [palette, setPalette] = useState(false);
  const status = usePoll(api.status, 3000);
  const s = status.data;
  const counts: Record<Screen, number | undefined> = {
    jobs: s?.app?.running || undefined,
    builds: s?.app?.builds,
    results: s?.app?.runs,
    mechanics: s?.rules_needing_recheck?.length || undefined,
    tests: s?.tests?.planned || undefined,
    data: undefined,
    settings: undefined,
  };

  return (
    <NavContext.Provider value={{ route, go }}>
      <div className="flex h-screen overflow-hidden">
        <nav className="flex w-[13.5rem] shrink-0 flex-col gap-5 border-r border-sidebar-border bg-sidebar px-3.5 py-4">
          <div className="flex h-6 items-center gap-2.5 px-1">
            <div className="size-3.5 rotate-45 border-2 border-primary" />
            <span className="cap text-[20px] font-bold text-heading">Dummy Thicc</span>
          </div>
          <button
            onClick={() => setPalette(true)}
            className="chs flex h-10 cursor-pointer items-center gap-2 border border-input bg-card px-2.5 text-muted-foreground hover:text-foreground"
          >
            <Search className="size-3.5" />
            <span className="flex-1 text-left">Search</span>
            <kbd className="num border border-input px-1.5 text-[10px]">⌘K</kbd>
          </button>
          <div className="flex flex-col gap-0.5">
            {SCREENS.map((x) => {
              const on = route.screen === x.screen;
              return (
                <button
                  key={x.screen}
                  style={x.gap ? { marginTop: 14 } : undefined}
                  onClick={() => go({ screen: x.screen })}
                  className={cn(
                    "cap flex h-10 cursor-pointer items-center gap-2.5 border-l-2 px-2.5 text-[15px] font-semibold",
                    on
                      ? "border-primary bg-sidebar-accent text-heading"
                      : "border-transparent text-muted-foreground hover:text-foreground",
                  )}
                >
                  <x.icon className="size-4" />
                  <span className="flex-1 text-left">{x.label}</span>
                  {counts[x.screen] != null && (
                    <span className={cn("num text-[11px]", on ? "text-primary" : "")}>{counts[x.screen]}</span>
                  )}
                </button>
              );
            })}
          </div>
          <div className="mt-auto px-1 text-[10px] leading-relaxed text-faint">
            {status.error ? (
              <span className="text-destructive">{status.error}</span>
            ) : s ? (
              <>
                <div className="num">
                  data v{s.data?.id ?? "?"} · {s.counts?.weapons} weapons
                </div>
                <div className="num">{s.counts?.enemies} enemies</div>
                <div className="num truncate" title={s.db}>
                  {s.db?.split("/").slice(-2).join("/")}
                </div>
              </>
            ) : (
              "connecting…"
            )}
          </div>
        </nav>
        <main className="min-w-0 flex-1 overflow-hidden">
          {route.screen === "jobs" && <Jobs />}
          {route.screen === "builds" && <Builds />}
          {route.screen === "results" && <Results />}
          {route.screen === "mechanics" && <Mechanics />}
          {route.screen === "tests" && <Tests />}
          {route.screen === "data" && <Data />}
          {route.screen === "settings" && <Settings />}
        </main>
      </div>
      <Palette open={palette} setOpen={setPalette} />
    </NavContext.Provider>
  );
}
