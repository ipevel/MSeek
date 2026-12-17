import { batch, cleanup, computed, effect, signal, type Signal } from "nsh";
import { nodes, regions, traffic, type Node, type Region } from "./fixtures/home";
import { businessHome, type LiveGroup, type TrafficView } from "./home/business";
import { business } from "./live";
import type { zh } from "./zh";

export type Mode = keyof typeof zh.modes;
export type Phase = keyof typeof zh.title;
export type GlobalVia = "node" | "region" | "auto" | "group" | "direct";

export function fastest(region: number): Node {
  const members = nodes.filter(server => server.region.index === region);
  return [...members].filter(server => server.latency !== null).sort((a, b) => a.latency! - b.latency!)[0] ?? members[0];
}

function sameList<T>(before: T[], after: T[], same: (a: T, b: T) => boolean) {
  return before.length === after.length && before.every((item, at) => same(item, after[at]));
}

const nobody: Node = { region: { name: "", index: -1, code: "", point: [], landIndex: null }, name: "", protocol: "", latency: null };

export function createHome() {
  const tab = signal(0);
  const live = businessHome();
  const isLive = () => business() !== null;
  const samplePhase = signal<Phase>("off");
  const phase = Object.assign(() => isLive() ? live.phase() : samplePhase(), { set: samplePhase.set });
  const sampleMode = signal<Mode>("smart");
  const mode: Signal<Mode> = Object.assign(() => isLive() ? live.mode() : sampleMode(), {
    set: (next: Mode) => { if (isLive()) live.setMode(next); else sampleMode.set(next); },
    update: (change: (value: Mode) => Mode) => mode.set(change(mode())),
  });
  const selections = signal([nodes[3], nodes[0], nodes[5], nodes[7]]);
  const globalNode = signal(nodes[3]);
  const automatic = signal(false);
  const globalVia = signal<GlobalVia>("node");
  const regionChoice = signal<(number | null)[]>([null, null, null, null]);
  const globalRegion = signal(0);
  const mainGroup = computed(() => live.groups().find(group => mode() === "global" ? group.name === "GLOBAL" : group.node !== null) ?? null);
  const node = computed(() => {
    if (isLive()) return mainGroup()?.node ?? nobody;
    if (mode() === "global") {
      if (globalVia() === "auto") return nodes[0];
      if (globalVia() === "region") return fastest(globalRegion());
      if (globalVia() !== "group") return globalNode();
    }
    return automatic() ? nodes[0] : selections()[0];
  });
  const bypass = computed(() => mode() === "direct" || (mode() === "global" && globalVia() === "direct"));
  const region = signal(-1);
  const query = signal("");
  const trafficNow = (): TrafficView => isLive() ? live.traffic() : traffic;
  const current = computed(() => phase() === "on" ? trafficNow() : null);
  const groupNodes = computed(() => isLive()
    ? (mode() === "global" ? [node()] : live.groups().flatMap(group => group.node ? [group.node] : [])).filter((item, at, list) => list.indexOf(item) === at)
    : [node(), ...selections().slice(1)], { equals: (before, after) => sameList(before, after, (a, b) => a.name === b.name && a.region === b.region && a.latency === b.latency && a.protocol === b.protocol) });
  const exits = computed(() => {
    const seen: Region[] = [];
    for (const server of groupNodes()) if (!seen.includes(server.region)) seen.push(server.region);
    return seen;
  }, { equals: (before, after) => sameList(before, after, (a, b) => a === b) });

  effect(() => {
    if (isLive()) return;
    const pending = phase();
    if (pending !== "connecting" && pending !== "disconnecting") return;
    const timer = setTimeout(() => {
      if (pending === "disconnecting") phase.set("off");
      else phase.set(mode() !== "direct" && node().latency === null ? "failed" : "on");
    }, pending === "connecting" ? 900 : 500);
    cleanup(() => clearTimeout(timer));
  });

  function activate() {
    if (isLive()) return live.activate();
    const next = { off: "connecting", connecting: "off", on: "disconnecting", disconnecting: "disconnecting", failed: "connecting" } as const;
    phase.set(next[phase()]);
  }

  function select(server: Node, group = 0) {
    if (isLive()) {
      const main = mainGroup() ?? live.groups().find(item => item.selectable);
      if (main) void live.selectIn(main.name, server.name).then(() => { if (phase() === "failed") live.activate(); });
      return;
    }
    batch(() => {
      if (mode() === "global") {
        globalNode.set(server);
        globalVia.set("node");
      }
      else {
        if (group === 0) automatic.set(false);
        selections.update(previous => previous.map((item, index) => index === group ? server : item));
        regionChoice.update(previous => previous.map((item, index) => index === group ? null : item));
      }
      if ((group === 0 || mode() === "global") && phase() !== "off") phase.set("connecting");
    });
  }

  function chooseRegion(region: number, group = 0) {
    batch(() => {
      if (mode() === "global") {
        globalRegion.set(region);
        globalVia.set("region");
      }
      else {
        if (group === 0) automatic.set(false);
        regionChoice.update(previous => previous.map((item, index) => index === group ? region : item));
        selections.update(previous => previous.map((item, index) => index === group ? fastest(region) : item));
      }
      if ((group === 0 || mode() === "global") && phase() !== "off") phase.set("connecting");
    });
  }
  const chosenRegion = (group = 0) => mode() === "global" ? (globalVia() === "region" ? globalRegion() : null)
    : group === 0 && automatic() ? null : regionChoice()[group];

  function chooseGlobal(via: GlobalVia) {
    batch(() => {
      globalVia.set(via);
      if (phase() !== "off") phase.set("connecting");
    });
  }

  return { tab, phase, mode, node, region, selections, query, current, groupNodes, exits, activate, select, automatic, globalVia, bypass, chooseGlobal,
    chooseRegion, chosenRegion,
    isLive,
    nodes: (): Node[] => isLive() ? live.nodes() : nodes,
    regions: (): Region[] => isLive() ? live.regions() : regions,
    traffic: trafficNow,
    problem: () => isLive() ? live.problem() : null,
    notice: () => isLive() ? live.notice() : null,
    groups: (): LiveGroup[] => isLive() ? live.groups() : [],
    selectIn: live.selectIn,
    chooseRegionIn: live.chooseRegion,
    regionChosenIn: live.regionChosen,
    regionsChosen: () => isLive() ? live.regionsChosen(mode() === "global" ? "GLOBAL" : undefined) : [],
    testDelays: live.testDelays,
    testing: () => live.testing(),
    delayProgress: () => isLive() ? live.delayProgress() : null,
    lastTest: () => isLive() ? live.lastTest() : null,
    previewing: () => isLive() && live.source() === "configuration",
  };
}

export type HomeState = ReturnType<typeof createHome>;
