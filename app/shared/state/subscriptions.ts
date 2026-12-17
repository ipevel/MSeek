import { regionNamed, sampleSettings, type Node } from "../fixtures/home";
import { documentOf, protocolLabel, protocolText, settingsFromDocument, type NodeSettings } from "../protocols";
import { businessHome } from "../home/business";
import type * as Api from "../api/types";
import { samples } from "../samples";
import { Clipboard, computed, effect, Picker, signal, untracked } from "nsh";
import { mkdir, unlink, writeFile } from "fs/promises";
import process from "process";
import { sources, type Source } from "../fixtures/subscriptions";
import { business, call, watched } from "../live";

export function incomingLink(raw: string) {
  if (!/^(mseek:\/\/|clash:\/\/install-config\?)/i.test(raw)) return raw;
  const match = raw.match(/[?&]url=([^&#]+)/i);
  try { return decodeURIComponent(match?.[1] ?? ""); } catch { return ""; }
}

export function inspectNodes(text: string) {
  const lines = text.trim().split(/\r?\n/).map(line => line.trim()).filter(Boolean);
  if (!lines.every(line => /^(vless|vmess|ss|ssr|trojan|hysteria2|hy2|tuic):\/\/\S+$/i.test(line))) return [];
  return lines.map(line => {
    const protocol = line.split(":")[0].toUpperCase();
    const fragment = line.split("#")[1];
    try { return fragment ? `${decodeURIComponent(fragment)} · ${protocol}` : protocol; }
    catch { return protocol; }
  });
}

function validate(url: string) {
  if (!/^https?:\/\/[a-z0-9-]+(?:\.[a-z0-9-]+)*(?::\d+)?(?:[/?#][^\s]*)?$/i.test(url)) throw new Error("invalid");
}

const GB = 1024 ** 3;
const gigabytes = (value: number) => Number((value / GB).toFixed(1));
const day = (seconds: number) => new Date(seconds * 1000).toISOString().slice(0, 10);
const broken = new Set(["no_nodes", "unusable", "expired", "traffic_used_up", "disabled", "provider_link_unavailable"]);

export function sourceOf(row: Api.ProfileRow, updating: boolean): Source {
  const usage = row.usage ?? undefined;
  return {
    id: row.id, name: row.name, kind: row.kind === "manual" ? "text" : row.kind === "link" ? "link" : "file", filename: row.kind === "file" ? row.name : undefined,
    nodes: row.proxyCount ?? 0, traffic: usage, active: row.active, autoUpdate: row.autoUpdate, inPool: row.inPool,
    usage: usage && (usage.upload || usage.download || usage.total)
      ? `${gigabytes(usage.upload + usage.download)} / ${usage.total ? `${gigabytes(usage.total)} GB` : "∞"}` : undefined,
    expires: usage?.expire ? day(usage.expire) : undefined,
    updated: 0, updatedAt: row.updatedAt, hours: row.hours, droppedEdits: row.droppedEdits || undefined,
    state: updating ? "updating" : broken.has(row.status) ? "broken" : row.updateFailed || row.status === "update_failed" ? "warning" : "ready",
  };
}

export const profileView = watched(api => api.Profiles.view(), { rows: [], active: null } satisfies Api.ProfilesView);

export function createSubscriptions(initial = samples ? sources : []) {
  const sampleRows = signal(initial);
  const updating = signal<string[]>([]);
  const liveRows = computed(() => profileView().rows.filter(row => row.kind !== "provider").map(row => sourceOf(row, updating().includes(row.id))));
  const rows = Object.assign(() => business() ? liveRows() : sampleRows(), { update: sampleRows.update });
  let next = 0;
  const wait = () => new Promise<void>(resolve => setTimeout(resolve, 450));
  function add(data: Omit<Source, "id" | "updated" | "state">) {
    const row: Source = { ...data, id: `external-${++next}`, updated: -1, state: "ready" };
    rows.update(items => [...items, row]);
    return row;
  }
  const sampleManual = signal<{ node: Node; settings: NodeSettings }[]>([]);
  const sampleNode = (settings: NodeSettings): Node =>
    ({ name: settings.name, protocol: protocolText(settings), region: regionNamed(settings.name) });
  const savedNodes = signal<Record<string, Node[]>>({});
  const listed = new Map<string, string>();
  const savedNode = (entry: Api.ProfileNode): Node =>
    ({ name: entry.name, protocol: protocolLabel(entry.protocol), region: businessHome().regionOf(entry.region), edited: entry.edited, editable: entry.editable });
  const sampleEdits = signal<Record<string, Record<string, NodeSettings>>>({});
  const editedLists = new Map<string, { base: Node[]; edits: Record<string, NodeSettings>; list: Node[] }>();
  function withSampleEdits(id: string, base: Node[]): Node[] {
    const edits = sampleEdits()[id];
    if (!edits) return base;
    const last = editedLists.get(id);
    if (last && last.base === base && last.edits === edits) return last.list;
    const list = base.map(node => edits[node.name] ? { ...node, protocol: protocolText(edits[node.name]), edited: true } : node);
    editedLists.set(id, { base, edits, list });
    return list;
  }
  const dropSampleEdits = (id: string) => sampleEdits.update(({ [id]: _, ...others }) => others);
  function setSampleEdit(id: string, name: string, settings?: NodeSettings) {
    sampleEdits.update(all => {
      const { [name]: _, ...rest } = all[id] ?? {};
      const next = settings ? { ...rest, [name]: settings } : rest;
      const { [id]: __, ...others } = all;
      return Object.keys(next).length ? { ...others, [id]: next } : others;
    });
  }
  effect(() => {
    const api = business();
    if (!api) return;
    const rows = profileView().rows;
    const present = new Set(rows.map(row => row.id));
    for (const id of [...listed.keys()]) if (!present.has(id)) listed.delete(id);
    untracked(() => savedNodes.update(all => Object.fromEntries(Object.entries(all).filter(([id]) => present.has(id)))));
    for (const row of rows) {
      const stamp = `${row.updatedAt}:${row.proxyCount ?? ""}:${row.status}`;
      if (listed.get(row.id) !== stamp) relist(api, row.id, stamp);
    }
  });
  let changes = 0;
  function relist(api: NonNullable<ReturnType<typeof business>>, id: string, stamp = `change:${++changes}`) {
    listed.set(id, stamp);
    void api.Profiles.nodes(id).then(list => {
      if (listed.get(id) === stamp) savedNodes.update(all => ({ ...all, [id]: list.map(savedNode) }));
    }).catch(reason => {
      if (listed.get(id) === stamp) listed.delete(id);
      console.error(String(reason));
    });
  }
  async function changeNodes(api: NonNullable<ReturnType<typeof business>>, id: string, change: () => Promise<void>) {
    try { await call(change); }
    finally { relist(api, id); }
  }
  const manualList = () => business() ? savedNodes().manual ?? [] : sampleManual().map(item => item.node);
  function checkName(name: string, previous?: string) {
    if (name !== previous && manualList().some(node => node.name === name)) throw new Error("duplicate_node");
  }
  async function addManualNode(settings: NodeSettings, rowName: string) {
    checkName(settings.name);
    const api = business();
    if (api) return changeNodes(api, "manual", () => api.Profiles.addManualNode(documentOf(settings)));
    sampleManual.update(list => [...list, { node: sampleNode(settings), settings }]);
    if (rows().some(item => item.id === "manual")) patch("manual", { nodes: sampleManual().length, updated: -1 });
    else rows.update(items => [...items, { id: "manual", name: rowName, kind: "text", nodes: 1, updated: -1, state: "ready" } as Source]);
  }
  function patch(id: string, changes: Partial<Source>) {
    rows.update(items => items.map(item => item.id === id ? { ...item, ...changes } : item));
  }
  function previewLink(url: string) {
    if (business()) return null;
    if (!/^https:\/\/sub\.example\.com\/s\/(7f3a|qr)$/.test(url)) return null;
    return { nodes: 24, remaining: 161.8, expires: "2026-12-31", nameKey: 0 };
  }
  async function importFromLink(url: string, name: string, autoUpdate = true, inPool = true, hours = 24) {
    validate(url);
    const api = business();
    if (api) return call(() => api.Profiles.importUrl(url, name || null, autoUpdate, hours, inPool));
    await wait();
    if (/\/(403|2b81d0)/.test(url)) throw new Error("forbidden");
    const preview = previewLink(url);
    return add({ kind: "link", url, autoUpdate, inPool, hours, name: name || (preview ? "" : url.split("/")[2]), nameKey: preview?.nameKey, nodes: 24, usage: "38.2 / 200 GB", expires: "2026-12-31" });
  }
  async function importText(text: string, name: string) {
    const nodes = inspectNodes(text).length;
    if (!nodes) throw new Error("unsupported");
    const api = business();
    if (api) return call(() => api.Profiles.importLinks(text, name));
    await wait();
    return add({ kind: "text", name, nodes });
  }
  async function importFile(label: string) {
    const [picked] = await Picker.pickFiles({ filters: [{ name: label, extensions: ["yaml", "yml", "json", "txt"] }], maxSize: 4194304 });
    if (!picked) return;
    if (!picked.file || !/\.(ya?ml|json|txt)$/i.test(picked.name)) throw new Error("unsupported");
    const api = business();
    if (api) return importThroughFile(api, picked.name, new Uint8Array(await picked.file.arrayBuffer()));
    return importFileText(picked.name, await picked.file.text());
  }
  async function importThroughFile(api: NonNullable<ReturnType<typeof business>>, filename: string, bytes: Uint8Array) {
    if (!process.dataDir) throw new Error("storage_failed");
    const folder = `${process.dataDir}/tmp/import`;
    const path = `${folder}/${filename.replace(/[\\/]/g, "_")}`;
    await mkdir(folder, { recursive: true });
    try {
      await writeFile(path, bytes);
      return await call(() => api.Profiles.importFile(path));
    }
    finally { await unlink(path).catch(() => undefined); }
  }
  async function importFileText(filename: string, text: string, name?: string) {
    const api = business();
    if (api) return importThroughFile(api, filename, new TextEncoder().encode(text));
    const count = inspectNodes(text).length || (/^\s*proxies:|"outbounds"\s*:/m.test(text) ? 18 : 0);
    if (!count) throw new Error("unsupported");
    return add({ kind: "file", filename, name: name?.trim() || filename, nodes: count });
  }
  function edit(id: string, name: string, url?: string) {
    if (!name) throw new Error("required");
    if (url !== undefined) validate(url);
    const api = business();
    if (api) return call(() => api.Profiles.edit(id, { name, url: url ?? null }));
    patch(id, url === undefined ? { name } : { name, url });
  }
  async function update(row: Source) {
    const api = business();
    if (api) {
      if (row.kind !== "link" || updating().includes(row.id)) return;
      updating.update(list => [...list, row.id]);
      try { await api.Profiles.update(row.id); }
      catch (error) { console.error(`update ${row.id}: ${String(error)}`); }
      finally { updating.update(list => list.filter(item => item !== row.id)); }
      return;
    }
    if (!row.url || row.state === "updating") return;
    patch(row.id, { state: "updating" });
    await wait();
    if (/\/(403|404)/.test(row.url)) patch(row.id, { state: "broken" });
    else if (row.url.includes("/503")) patch(row.id, { state: "warning" });
    else patch(row.id, { state: "ready", updated: -1 });
  }
  async function copy(url: string) {
    if (await Clipboard.writeText(url) === "failed") throw new Error("clipboard");
  }
  return { listSubscriptions: () => rows(), addManualNode,
    manualNodes: manualList,
    savedNodes: (id: string): Node[] | undefined => savedNodes()[id],
    withSampleEdits,
    async nodeSettings(id: string, node: Node): Promise<NodeSettings> {
      const api = business();
      if (api) return settingsFromDocument(await call(() => api.Profiles.node(id, node.name)));
      const kept = id === "manual" ? sampleManual().find(item => item.node.name === node.name)?.settings : sampleEdits()[id]?.[node.name];
      return kept ?? sampleSettings(node);
    }, importFromLink, importFile, importFileText, importText, edit, update, copy,
    async editNode(id: string, name: string, settings: NodeSettings) {
      if (id === "manual") checkName(settings.name, name);
      else if (settings.name.trim() !== name.trim()) throw new Error("invalid");
      const api = business();
      if (api) return changeNodes(api, id, id === "manual"
        ? () => api.Profiles.editManualNode(name, documentOf(settings))
        : () => api.Profiles.editNode(id, name, documentOf(settings)));
      if (id === "manual") sampleManual.update(list => list.map(item => item.node.name === name ? { node: sampleNode(settings), settings } : item));
      else setSampleEdit(id, name, settings);
    },
    async restoreNode(id: string, name: string) {
      if (id === "manual") throw new Error("invalid");
      const api = business();
      if (api) return changeNodes(api, id, () => api.Profiles.restoreNode(id, name));
      setSampleEdit(id, name);
    },
    async removeManualNode(name: string) {
      const api = business();
      if (api) return changeNodes(api, "manual", () => api.Profiles.removeManualNode(name));
      sampleManual.update(list => list.filter(item => item.node.name !== name));
      if (sampleManual().length) patch("manual", { nodes: sampleManual().length });
      else rows.update(items => items.filter(item => item.id !== "manual"));
    },
    load: wait, inspectNodes, previewLink,
    configure: (id: string, changes: Partial<Pick<Source, "autoUpdate" | "inPool" | "hours">>) => {
      const api = business();
      if (api) return void call(async () => {
        const row = rows().find(item => item.id === id);
        if (changes.hours != null && row?.hours !== changes.hours) await api.Profiles.edit(id, { hours: changes.hours });
        if (changes.inPool != null && row?.inPool !== changes.inPool) await api.Profiles.setInPool(id, changes.inPool);
        if (changes.autoUpdate != null && row?.autoUpdate !== changes.autoUpdate) await api.Profiles.setAutoUpdate(id, changes.autoUpdate);
      }).catch(error => console.error(String(error)));
      patch(id, changes);
    },
    remove: (id: string) => {
      const api = business();
      if (api) return call(() => api.Profiles.remove(id));
      if (id === "manual") sampleManual.set([]);
      dropSampleEdits(id);
      rows.update(items => items.filter(item => item.id !== id));
    },
    paste: () => Clipboard.readText(), scan: (nodes: boolean) => nodes ? "vless://sample@hk.example:443#HK" : "https://sub.example.com/s/qr" };
}

export const subscriptionStore = createSubscriptions();
