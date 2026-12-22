import { useState } from "react";
import { Boxes, Crosshair, ListChecks, Search } from "lucide-react";
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarHeader,
  SidebarInset,
  SidebarMenu,
  SidebarMenuBadge,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarProvider,
} from "@/components/ui/sidebar";
import { Palette } from "@/components/palette";
import { NavContext, type Route, type Screen } from "@/lib/nav";
import { api, usePoll } from "@/lib/api";
import { Jobs } from "@/screens/Jobs";
import { Builds } from "@/screens/Builds";
import { Results } from "@/screens/Results";

const SCREENS: { screen: Screen; label: string; icon: typeof ListChecks }[] = [
  { screen: "jobs", label: "Jobs", icon: ListChecks },
  { screen: "builds", label: "Builds", icon: Boxes },
  { screen: "results", label: "Results", icon: Crosshair },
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
  };

  return (
    <NavContext.Provider value={{ route, go }}>
      <SidebarProvider style={{ "--sidebar-width": "13rem" } as React.CSSProperties}>
        <Sidebar collapsible="none" className="h-screen border-r">
          <SidebarHeader className="h-12 justify-center border-b px-4">
            <div className="flex items-center gap-2">
              <div className="size-3 rotate-45 border-2 border-primary" />
              <span className="font-semibold tracking-tight">wfsim</span>
            </div>
          </SidebarHeader>
          <SidebarContent>
            <SidebarGroup>
              <SidebarGroupContent>
                <SidebarMenu>
                  <SidebarMenuItem>
                    <SidebarMenuButton onClick={() => setPalette(true)} className="text-muted-foreground">
                      <Search /> Search <kbd className="ml-auto font-mono text-[10px]">⌘K</kbd>
                    </SidebarMenuButton>
                  </SidebarMenuItem>
                  {SCREENS.map((x) => (
                    <SidebarMenuItem key={x.screen}>
                      <SidebarMenuButton isActive={route.screen === x.screen} onClick={() => go({ screen: x.screen })}>
                        <x.icon /> {x.label}
                      </SidebarMenuButton>
                      {counts[x.screen] != null && (
                        <SidebarMenuBadge className="num text-muted-foreground">{counts[x.screen]}</SidebarMenuBadge>
                      )}
                    </SidebarMenuItem>
                  ))}
                </SidebarMenu>
              </SidebarGroupContent>
            </SidebarGroup>
          </SidebarContent>
          <SidebarFooter className="border-t text-[11px] text-muted-foreground">
            {status.error ? (
              <span className="text-destructive">{status.error}</span>
            ) : s ? (
              <div className="space-y-0.5 px-1">
                <div>
                  data v{s.data?.id ?? "?"} · <span className="num">{s.counts?.weapons}</span> weapons ·{" "}
                  <span className="num">{s.counts?.enemies}</span> enemies
                </div>
                <div className="truncate" title={s.db}>
                  {s.db?.split("/").slice(-2).join("/")}
                </div>
              </div>
            ) : (
              "connecting…"
            )}
          </SidebarFooter>
        </Sidebar>
        <SidebarInset className="h-screen overflow-hidden">
          {route.screen === "jobs" && <Jobs />}
          {route.screen === "builds" && <Builds />}
          {route.screen === "results" && <Results />}
        </SidebarInset>
      </SidebarProvider>
      <Palette open={palette} setOpen={setPalette} />
    </NavContext.Provider>
  );
}
