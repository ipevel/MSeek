import type { Usage } from "../api/types";
import { unlimited, usageOf } from "../traffic";
import { computed, effect, signal, untracked } from "nsh";
import { cities, nodes, regions, type Node } from "../fixtures/home";
import { accountStore } from "../state/account";
import { planStore } from "../state/plans";
import { profileView, subscriptionStore } from "../state/subscriptions";
import { business, call } from "../live";
import { businessHome } from "./business";
import { shown } from "../strings/feedback";
import { accountStrings } from "../strings/account";
import { subscriptionStrings } from "../strings/subscriptions";
import { zh } from "../zh";

export interface Profile {
  key: string; title: string; detail: string;
  traffic?: Usage;
  provider?: string; host?: string; plan?: number; usage?: string; expires?: string; nodes?: number;
}

function liveProfiles(): Profile[] {
  const words = subscriptionStrings[shown()];
  const accounts = accountStore.listAccounts();
  return profileView().rows.map(row => {
    const nodes = row.proxyCount ?? 0;
    if (row.kind !== "provider") return { key: `source:${row.id}`, traffic: row.usage ?? undefined, title: row.name, detail: words.nodes(nodes), nodes };
    const account = accounts.find(item => item.providerId === row.providerId);
    const usage = row.usage ?? undefined;
    return { key: `provider:${row.id}`, host: account?.provider.host, plan: row.remoteId ?? undefined, provider: account?.provider.name, traffic: usage, nodes,
      usage: usage ? `${(usage.upload + usage.download) / 1024 ** 3 | 0} / ${usage.total ? `${usage.total / 1024 ** 3 | 0} GB` : unlimited}` : undefined,
      expires: usage?.expire ? new Date(usage.expire * 1000).toISOString().slice(0, 10) : undefined,
      title: row.name, detail: [account?.provider.name, zh.count(nodes)].filter(Boolean).join(" · ") };
  });
}
export const idOf = (key: string) => key.slice(key.indexOf(":") + 1);

export function profiles(): Profile[] {
  if (business()) return liveProfiles();
  const words = subscriptionStrings[shown()];
  const plans = accountStrings[shown()].names;
  return [
    ...accountStore.listAccounts().flatMap(account => account.subscriptions
      .filter(plan => plan.status !== "expired" && plan.status !== "disabled" && plan.nodes > 0)
      .map(plan => ({ key: `provider:${account.provider.name}:${plan.id}`, host: account.provider.host, plan: plan.id, provider: account.provider.name,
        usage: plan.total ? `${plan.used} / ${plan.total} GB` : `${plan.used} GB / ${unlimited}`,
        traffic: usageOf(plan.upload ?? 0, plan.used - (plan.upload ?? 0), plan.total, plan.expires), expires: plan.expires as string | undefined, nodes: plan.nodes,
        title: plan.localName ?? plan.name ?? plans[plan.id] ?? plans[0], detail: `${account.provider.name} · ${zh.count(plan.nodes)}` }))),
    ...subscriptionStore.listSubscriptions().filter(source => source.state !== "broken").map(source => ({
      key: `source:${source.id}`, traffic: source.traffic,
      title: source.name || words.names[source.nameKey ?? 0], detail: words.nodes(source.nodes), nodes: source.nodes,
    })),
  ];
}

export const hasProfile = () => profiles().length > 0;

export const profile = signal(0);
const singleProfile = () => profiles()[Math.min(profile(), profiles().length - 1)];

export const combine = signal(false);
const combined = signal<string[]>([]);
let poolLoaded = false;
effect(() => {
  if (poolLoaded || !business() || !profileView().rows.length) return;
  poolLoaded = true;
  const pool = profileView().rows.filter(row => row.inPool).map(row => row.id);
  if (pool.length > 1) {
    combined.set(profiles().filter(item => pool.includes(idOf(item.key))).map(item => item.key));
    combine.set(true);
  }
});
export function usedProfiles(): Profile[] {
  if (business()) {
    if (combine()) {
      const pool = profileView().rows.filter(row => row.inPool).map(row => row.id);
      return profiles().filter(item => pool.includes(idOf(item.key)));
    }
    const active = profileView().active;
    const found = profiles().find(item => idOf(item.key) === active);
    return found ? [found] : profiles().slice(0, 1);
  }
  const single = singleProfile();
  if (!combine()) return single ? [single] : [];
  const used = profiles().filter(item => combined().includes(item.key));
  return used.length ? used : single ? [single] : [];
}
export const chosenProfile = () => usedProfiles()[0] ?? singleProfile();
export const isUsed = (key: string) => usedProfiles().some(item => item.key === key);
const usedKeys = computed(() => usedProfiles().map(item => item.key).join("\n"));
let lastUsed: string | undefined;
effect(() => {
  const used = usedKeys();
  if (lastUsed !== undefined && used !== lastUsed) untracked(() => businessHome().forgetRegionPicks());
  lastUsed = used;
});
export function useProfile(key: string) {
  const index = profiles().findIndex(item => item.key === key);
  if (index < 0) return;
  const api = business();
  if (api && !combine()) {
    activationError.set("");
    if (!isUsed(key)) businessHome().forgetRegionPicks();
    return void call(() => api.Profiles.activate(idOf(key))).catch(error => activationError.set(String((error as Error).message)));
  }
  if (!combine()) { profile.set(index); return; }
  if (api) {
    activationError.set("");
    if (isUsed(key) && usedProfiles().length === 1) return;
    businessHome().forgetRegionPicks();
    return void call(() => api.Profiles.setEnabled(idOf(key), !isUsed(key)))
      .catch(error => activationError.set(String(error.message)));
  }
  combined.update(list => list.includes(key) ? (list.length > 1 ? list.filter(item => item !== key) : list) : [...list, key]);
}
export const activationError = signal("");
export function setCombine(on: boolean) {
  const first = chosenProfile();
  if (on) combined.set(usedProfiles().map(item => item.key));
  else {
    const index = first ? profiles().findIndex(item => item.key === first.key) : -1;
    if (index >= 0) profile.set(index);
  }
  combine.set(on);
  if (!on && business() && first) planStore.use(planStore.current(), [idOf(first.key)]);
}

planStore.follow(() => usedProfiles().map(item => idOf(item.key)));

const made = new Map<string, Node[]>();
const measured = new Map<string, { saved: Node[]; live: Node[]; list: Node[] }>();
function withLatency(key: string, saved: Node[]): Node[] {
  const live = isUsed(key) ? businessHome().nodes() : [];
  if (!live.length) return saved;
  const last = measured.get(key);
  if (last && last.saved === saved && last.live === live) return last.list;
  const latency = new Map(live.map(node => [node.name, node.latency]));
  const list = saved.map(node => latency.has(node.name) ? { ...node, latency: latency.get(node.name) } : node);
  measured.set(key, { saved, live, list });
  return list;
}
export function nodesOf(key: string, count: number): Node[] {
  if (business()) return withLatency(key, subscriptionStore.savedNodes(idOf(key)) ?? []);
  if (key.startsWith("provider:")) return subscriptionStore.withSampleEdits(idOf(key), nodes);
  if (key === "source:manual") return subscriptionStore.manualNodes();
  const id = `${key}:${count}`;
  const list = made.get(id) ?? makeNodes(key, count);
  made.set(id, list);
  return subscriptionStore.withSampleEdits(idOf(key), list);
}
function makeNodes(key: string, count: number): Node[] {
  const kinds = ["Hysteria2", "Trojan", "VLESS Reality", "Shadowsocks"];
  const seen = [0, 0, 0, 0, 0];
  const seed = [...key].reduce((sum, letter) => sum + letter.charCodeAt(0), 0);
  return Array.from({ length: Math.min(count, 40) }, (_, index) => {
    const region = regions[(index + seed) % regions.length];
    seen[region.index] += 1;
    const latency = region.index === 3 && index % 3 === 0 ? null : [32, 48, 96, 70, 186][region.index] + (index * 7) % 30;
    return { region, name: `${cities[region.index]} ${String(seen[region.index]).padStart(2, "0")}`, protocol: kinds[(index + seed) % kinds.length], latency };
  });
}
