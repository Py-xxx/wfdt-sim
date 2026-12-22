// A tiny in-memory router: which screen, and what is selected on it.
import { createContext, useContext } from "react";

export type Screen = "jobs" | "builds" | "results";
export interface Route {
  screen: Screen;
  /** Job id, build name or run id. */
  id?: string | number;
}

export const NavContext = createContext<{ route: Route; go: (r: Route) => void }>({
  route: { screen: "jobs" },
  go: () => {},
});

export const useNav = () => useContext(NavContext);
