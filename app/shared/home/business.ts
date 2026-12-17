import { computed, effect, lifecycle, signal, untracked } from "nsh";
import type * as Api from "../api/types";
import type { Node, Region } from "../fixtures/home";
import { mapPoint } from "../geo";
import { business, codeOf, errorText, size, watched } from "../live";
import { say, shown } from "../strings/feedback";
import { latencyStore } from "../state/latency";

export type Phase = "off" | "connecting" | "on" | "disconnecting" | "failed";
export type Mode = "smart" | "global" | "direct";

export interface LiveRegion {
  region: Region; nodes: Node[];
  via: string | null;
  own: boolean;
}

export interface LiveGroup {
  name: string; kind: string; now: string; selectable: boolean;
  auto: string | null;
  regions: LiveRegion[];
  others: string[];
  node: Node | null;
}
const automatic = new Set(["URLTest", "Fallback", "LoadBalance"]);
const GLOBAL = "GLOBAL";

export interface TrafficView {
  elapsed: string; down: string; up: string; total: string; received: string; sent: string;
  samples: { down: number; up: number }[];
}

const toMode = { rule: "smart", global: "global", direct: "direct" } as const satisfies Record<Api.Mode, Mode>;
const fromMode = { smart: "rule", global: "global", direct: "direct" } as const satisfies Record<Mode, Api.Mode>;

const idle: Api.TunnelState = {
  phase: "idle", mode: "rule", startedAtMs: 0, tunEnabled: false, systemProxyEnabled: false, takeover: "none",
  canTakeOver: false, coreAvailable: false, traffic: { up: 0, down: 0, upTotal: 0, downTotal: 0 },
  history: { up: [], down: [] }, lastError: null,
};
const stopped = new Set<Api.Phase>(["recoveryFailed", "needsApproval", "needsReboot", "otherUser"]);
const other: readonly [string, string] = ["其他地区", "Other"];

const clock = (ms: number) => {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  const two = (value: number) => String(value).padStart(2, "0");
  return `${two(Math.floor(seconds / 3600))}:${two(Math.floor(seconds / 60) % 60)}:${two(seconds % 60)}`;
};

export function createBusinessHome() {
  const tunnel = watched(api => api.Tunnel.state(), idle);
  const panel = watched(api => api.Home.panel(), { source: "configuration", mode: "rule", groups: [] } satisfies Api.HomePanel);
  const info = computed(() => { shown(); return business()?.Home.regions() ?? []; });

  const known = new Map<string, Region>();
  function regionOf(code: string): Region {
    let region = known.get(code);
    if (!region) {
      const place = info().find(item => item.code === code);
      region = {
        get name() { return info().find(item => item.code === code)?.name ?? say(other); },
        index: known.size, code, point: place ? mapPoint(place.lon, place.lat) : [], landIndex: null,
      };
      known.set(code, region);
    }
    return region;
  }

  const groups = computed<LiveGroup[]>(() => {
    const raw = panel().groups;
    const views = raw.map(group => {
      const regions = group.regions.map(row => {
        const region = regionOf(row.code);
        const nodes = row.nodes.map(item => ({ region, name: item.name, protocol: item.kind, latency: item.delayMs ?? null }));
        return { region, nodes, via: null as string | null, own: true };
      });
      return { name: group.name, kind: group.kind, now: group.now, selectable: group.selectable, auto: group.autoMember ?? null,
        others: group.others, regions, node: null as Node | null };
    });
    for (const view of views) {
      let at: typeof view | undefined = view;
      for (let hop = 0; at && hop < 8; hop++) {
        const now: string = at.now;
        const found = at.regions.flatMap(row => row.nodes).find(item => item.name === now);
        if (found) { view.node = found; break; }
        at = views.find(item => item.name === now);
      }
    }
    const regionIn = (name: string) => {
      const member = views.find(item => item.name === name);
      return member && automatic.has(member.kind) && member.regions.length === 1 && member.others.length === 0 ? member.regions[0] : null;
    };
    const order = (region: Region) => { const at = info().findIndex(item => item.code === region.code); return at < 0 ? Infinity : at; };
    for (const view of views) {
      const standing = view.others.filter(name => name !== view.auto && regionIn(name));
      for (const name of standing) {
        const row = regionIn(name)!;
        const mine = view.regions.find(item => item.region === row.region);
        if (mine?.via) continue;
        if (mine) mine.via = name;
        else view.regions.push({ region: row.region, nodes: row.nodes, via: name, own: false });
        view.others = view.others.filter(other => other !== name);
      }
      if (standing.length) view.regions.sort((a, b) => order(a.region) - order(b.region));
    }
    return views;
  });
  const nodes = computed(() => {
    const seen = new Map<string, Node>();
    for (const group of groups()) for (const row of group.regions) for (const item of row.nodes) if (!seen.has(item.name)) seen.set(item.name, item);
    return [...seen.values()];
  });
  const regions = computed(() => {
    const list: Region[] = [];
    for (const item of nodes()) if (!list.includes(item.region)) list.push(item.region);
    return list;
  });

  const tunnelPhase = computed(() => tunnel().phase);
  const tunnelMode = computed(() => tunnel().mode);
  const chosenMode = signal<Mode | null>(null);
  effect(() => { if (chosenMode() && fromMode[chosenMode()!] === tunnelMode()) chosenMode.set(null); });
  const mode = computed(() => chosenMode() ?? toMode[tunnelMode()]);

  const intent = signal<"connect" | "disconnect" | null>(null);
  const failure = signal<unknown>(null);
  effect(() => {
    const now = tunnelPhase();
    const wanted = intent();
    if (wanted === "connect" && (now === "connected" || stopped.has(now))) intent.set(null);
    if (wanted === "disconnect" && (now === "idle" || now === "unavailable")) intent.set(null);
  });
  const phase = computed<Phase>(() => {
    const now = tunnelPhase();
    if (intent() === "connect") return now === "connected" ? "on" : "connecting";
    if (intent() === "disconnect") return "disconnecting";
    if (now === "connected") return "on";
    if (now === "connecting" || now === "recovering") return "connecting";
    if (now === "disconnecting") return "disconnecting";
    if (failure() !== null || stopped.has(now)) return "failed";
    return "off";
  });
  const problem = computed(() => {
    if (phase() !== "failed") return null;
    const last = tunnel().lastError;
    const refused = failure();
    if (refused !== null) return errorText(last && last.code === codeOf(refused) ? last : refused);
    return last ? errorText(last) : errorText(tunnelPhase());
  });

  async function run(wanted: "connect" | "disconnect", call: () => Promise<void>) {
    failure.set(null);
    refusal.set(null);
    intent.set(wanted);
    try { await call(); }
    catch (error) {
      intent.set(null);
      if (wanted === "connect") failure.set(error);
    }
  }
  function activate() {
    const api = business();
    if (!api || phase() === "disconnecting") return;
    if (phase() === "on" || phase() === "connecting") void run("disconnect", () => api.Tunnel.disconnect());
    else void run("connect", () => api.Tunnel.connect());
  }
  const refusal = signal<unknown>(null);
  let refusalTimer: ReturnType<typeof setTimeout> | undefined;
  const settleGlobal = signal(false);
  function setMode(next: Mode) {
    const api = business();
    if (!api) return;
    chosenMode.set(next);
    settleGlobal.set(next === "global");
    refusal.set(null);
    api.Tunnel.setMode(fromMode[next]).catch(error => {
      chosenMode.set(null);
      settleGlobal.set(false);
      refusal.set(error);
      clearTimeout(refusalTimer);
      refusalTimer = setTimeout(() => refusal.set(null), 6000);
    });
  }
  const notice = computed(() => refusal() === null ? null : errorText(refusal()));

  const testing = signal(false);
  const lastTest = signal<Api.DelayResult | null>(null);
  const delayProgress = watched(async api => api.Home.delayProgress(), { done: 0, total: 0 } satisfies Api.DelayProgress);
  async function testDelays(group?: string) {
    const api = business();
    if (!api || testing()) return;
    testing.set(true);
    try {
      const result = await api.Home.testDelays(group ?? null, latencyStore.value());
      lastTest.set(result);
      return result;
    }
    catch (error) { console.error(`delay test: ${codeOf(error)}`); }
    finally { testing.set(false); }
  }
  const switching = new Map<string, string>();
  async function select(group: string, proxy: string) {
    switching.set(group, proxy);
    try { await business()?.Home.selectProxy(group, proxy); }
    finally { if (switching.get(group) === proxy) switching.delete(group); }
  }

  const picks = signal<Record<string, string>>({});
  const release = (group: string) => {
    if (picks()[group] !== undefined) picks.update(({ [group]: _, ...rest }) => rest);
  };
  const fastestOf = (members: Node[]) => members.reduce<Node | null>((found, item) =>
    item.latency != null && (found?.latency == null || item.latency < found.latency) ? item : found, null) ?? members[0] ?? null;
  const fastestIn = (row: LiveRegion) => fastestOf(row.nodes);
  effect(() => {
    for (const [name, code] of Object.entries(picks())) {
      const group = groups().find(item => item.name === name);
      const row = group?.regions.find(item => item.region.code === code);
      const fastest = row && fastestIn(row);
      if (group?.selectable && fastest && fastest.name !== group.now && switching.get(name) !== fastest.name) {
        void select(name, fastest.name).catch(() => release(name));
      }
    }
  });
  const forgetRegionPicks = () => { if (Object.keys(picks()).length) picks.set({}); };
  async function selectIn(group: string, proxy: string) {
    release(group);
    await select(group, proxy);
  }
  async function chooseRegion(group: LiveGroup, row: LiveRegion) {
    if (row.via) return selectIn(group.name, row.via);
    const fastest = fastestIn(row);
    if (!fastest) return;
    picks.update(previous => ({ ...previous, [group.name]: row.region.code }));
    try { if (fastest.name !== group.now) await select(group.name, fastest.name); }
    catch (error) { release(group.name); throw error; }
  }
  const globalGroup = () => groups().find(item => item.name === GLOBAL);
  const globalNodes = () => (globalGroup()?.regions ?? []).filter(row => row.own).flatMap(row => row.nodes);
  async function chooseFastestGlobal() {
    if (!globalNodes().some(item => item.latency != null)) await testDelays(GLOBAL);
    const group = globalGroup();
    const fastest = fastestOf(globalNodes());
    if (mode() !== "global" || !group?.selectable || group.node || !fastest) return;
    await selectIn(GLOBAL, fastest.name).catch(error => console.error(`global node: ${codeOf(error)}`));
  }
  effect(() => {
    if (!settleGlobal() || mode() !== "global" || testing()) return;
    const group = globalGroup();
    if (!group) return;
    settleGlobal.set(false);
    if (group.selectable && !group.node) untracked(() => void chooseFastestGlobal());
  });
  const regionChosen = (group: LiveGroup, row: LiveRegion) => row.via !== null ? group.now === row.via : picks()[group.name] === row.region.code;
  const regionsChosen = (only?: string) => groups().filter(group => only === undefined || group.name === only)
    .flatMap(group => group.regions.filter(row => regionChosen(group, row)).map(row => row.region));

  const second = signal(0);
  effect(() => {
    if (tunnelPhase() !== "connected" || lifecycle() === "background") return;
    const timer = setInterval(() => second.set(Date.now()), 1000);
    return () => clearInterval(timer);
  });
  const traffic = computed<TrafficView>(() => {
    second();
    const state = tunnel();
    const rate = (value: number) => business()?.I18n.format.rate(value) ?? `${size(value)}/s`;
    const megabytes = (value: number) => value / 1048576;
    return {
      elapsed: clock(state.startedAtMs ? Date.now() - state.startedAtMs : 0),
      down: rate(state.traffic.down), up: rate(state.traffic.up),
      total: size(state.traffic.upTotal + state.traffic.downTotal),
      received: size(state.traffic.downTotal), sent: size(state.traffic.upTotal),
      samples: state.history.down.map((down, index) => ({ down: megabytes(down), up: megabytes(state.history.up[index] ?? 0) })),
    };
  });

  const source = () => panel().source;
  return { tunnel, tunnelPhase, groups, nodes, regions, mode, setMode, phase, problem, notice, activate, testing, testDelays, delayProgress, lastTest, selectIn,
    chooseRegion, regionChosen, regionsChosen, forgetRegionPicks, traffic, source, regionOf };
}

export type BusinessHome = ReturnType<typeof createBusinessHome>;

let shared: BusinessHome | undefined;
export const businessHome = () => shared ??= createBusinessHome();
