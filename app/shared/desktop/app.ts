import { batch, host, signal } from "nsh";
import { os } from "../../ui/Desktop";
import { createSettings } from "../state/settings";
import { createHome, type HomeState } from "../state";
import { desktopSettings } from "./settings/live";

export interface Route { id: string; arg?: string }

export function createNav(root = "root") {
  const stack = signal<Route[]>([{ id: root }]);
  return {
    stack: () => stack(),
    top: () => stack()[stack().length - 1],
    depth: () => stack().length,
    push: (id: string, arg?: string) => stack.update(list => [...list, { id, arg }]),
    pop: () => stack.update(list => list.length > 1 ? list.slice(0, -1) : list),
    popTo: (depth: number) => stack.update(list => list.slice(0, Math.max(1, depth))),
    reset: () => stack.set([{ id: root }]),
  };
}
export type Nav = ReturnType<typeof createNav>;

export const entries = [0, 1, 2, 4, 5] as const;
export type Entry = typeof entries[number];

export type Pending =
  | { kind: "import"; url: string; name: string }
  | { kind: "provider"; url: string }
  | { kind: "file"; path: string }
  | { kind: "restore"; path: string };

export function createDesktop(home: HomeState = createHome()) {
  const settings = createSettings(os, "ready", desktopSettings);
  const navs: Record<number, Nav> = { 0: createNav(), 1: createNav(), 2: createNav(), 4: createNav(), 5: createNav() };
  function go(entry: Entry, route?: string, arg?: string) {
    batch(() => {
      home.tab.set(entry);
      if (route) {
        navs[entry].reset();
        navs[entry].push(route, arg);
      }
    });
  }
  const pending = signal<Pending | null>(null);
  const needsAuthorization = signal(host.params.authorize === true);
  const authorizing = signal(false);
  const offline = signal(host.params.offline === true);
  return {
    home, settings, navs, go, pending, needsAuthorization, authorizing, offline,
    nav: () => navs[home.tab()] ?? navs[0],
    back: () => (navs[home.tab()] ?? navs[0]).pop(),
    canGoBack: () => (navs[home.tab()] ?? navs[0]).depth() > 1,
  };
}
export type DesktopApp = ReturnType<typeof createDesktop>;
