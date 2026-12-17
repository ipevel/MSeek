import { samples } from "../samples";
import { cleanup, Clipboard, computed, signal } from "nsh";
import { confirmAction, createFeedback } from "../../ui/Feedback";
import type { Platform } from "../../ui/skin";
import { activityFixtures, levels, type Connection, type LogEntry, type Scenario } from "../fixtures/activity";
import type * as Api from "../api/types";
import { business, call } from "../live";
import { businessHome } from "../home/business";
import { mkdir, writeFile } from "fs/promises";
import { homedir } from "os";

const time = (ms: number) => {
  const date = new Date(ms);
  return [date.getHours(), date.getMinutes(), date.getSeconds()].map(part => String(part).padStart(2, "0")).join(":");
};
const levelOf: Record<Api.LogLevel, LogEntry["level"]> = { debug: "debug", info: "info", warning: "warn", error: "errorLevel" };

export function businessActivity(api: Api.MSeek) {
  const numbers = new Map<string, number>();
  const ids = new Map<number, string>();
  let next = 0;
  const number = (id: string) => {
    let value = numbers.get(id);
    if (value === undefined) { value = next++; numbers.set(id, value); ids.set(value, id); }
    return value;
  };
  const forgetClosed = (list: Api.ConnectionRow[]) => {
    const open = new Set(list.map(row => row.id));
    for (const [id, value] of numbers) if (!open.has(id)) { numbers.delete(id); ids.delete(value); }
  };
  const connection = (row: Api.ConnectionRow): Connection => ({
    id: number(row.id), host: row.host, protocol: row.network.toLowerCase() === "udp" ? "UDP" : "TCP", process: row.process, rule: row.rule,
    route: row.chains.join(" → "), source: row.source, target: row.destination,
    rate: Math.round(row.down / 1000), volume: Math.round(row.download / 1000), up: Math.round(row.upload / 1000),
    duration: Math.max(0, Math.floor((Date.now() - row.startedAtMs) / 1000)), started: time(row.startedAtMs),
  });
  const entry = (row: Api.LogRow): LogEntry => ({ id: row.seq, time: time(row.timeMs), level: levelOf[row.level], message: row.message });
  const history = () => {
    const { down, up } = businessHome().tunnel().history;
    return down.map((value, index) => ({ down: value / 1e6, up: (up[index] ?? 0) / 1e6 }));
  };
  let rows: Connection[] = [];
  let seq = 0;
  return {
    async listActivity() {
      const page = api.Activity.logs(0, "debug", "");
      seq = page.nextSeq;
      return { connections: rows, logs: page.rows.map(entry).reverse(), samples: history() };
    },
    subscribe(receive: (rows: Connection[], entries: LogEntry[], history: { down: number; up: number }[]) => void) {
      const stopConnections = api.Activity.onConnections(list => {
        forgetClosed(list);
        rows = list.map(connection);
        receive(rows, [], history());
      });
      const stopLogs = api.Activity.onLogs(() => {
        const page = api.Activity.logs(seq, "debug", "");
        seq = page.nextSeq;
        if (page.rows.length) receive(rows, page.rows.map(entry), history());
      });
      return () => { stopConnections(); stopLogs(); };
    },
    async closeConnections(list: number[]) {
      if (list.length > 1 && list.length === rows.length) await call(() => api.Activity.closeAll());
      else for (const key of list.map(id => ids.get(id)).filter(key => key !== undefined)) await call(() => api.Activity.closeConnection(key));
      rows = rows.filter(row => !list.includes(row.id));
      return rows;
    },
    async exportLogs(text: string) {
      const folder = `${homedir()}/Documents`;
      const name = `mseek-${new Date().toISOString().slice(0, 19).replace(/[:T]/g, "-")}.log`;
      await mkdir(folder, { recursive: true });
      await writeFile(`${folder}/${name}`, text);
      return { name, text };
    },
  };
}
import { activity } from "../strings/activity";
import { common, translate, type Language } from "../strings/feedback";

export function maskLog(text: string) {
  return text.replace(/\b[a-z][\w+.-]*:\/\/\S+/gi, "***")
    .replace(/(authorization|password|passwd|token|credential|secret|api[-_]?key|密码|凭证)["']?\s*[:：=].*/gi, "$1=***");
}

export function createActivity(platform: Platform, language: () => Language, scenario: Scenario = samples ? "ready" : "empty") {
  const layer = business();
  const api = layer ? businessActivity(layer) : activityFixtures(platform, scenario);
  const feedback = createFeedback();
  const text = (key: keyof typeof activity) => translate(language(), activity[key]);
  const phase = signal<"loading" | "ready" | "error">("loading");
  const connections = signal<Connection[]>([]);
  const samples = signal<{ down: number; up: number }[]>([]);
  const entries = signal<LogEntry[]>([]);
  const paused = signal(false);
  const pending = signal<LogEntry[]>([]);
  const selected = signal<number | null>(null);
  const detail = computed(() => connections().find(row => row.id === selected()));
  const protocol = signal<"all" | "TCP" | "UDP">("all");
  const query = signal("");
  const logQuery = signal("");
  const level = signal<LogEntry["level"]>("info");
  const sort = signal<"rate" | "volume" | "duration" | "host">("rate");
  const descending = signal(true);
  const filtered = computed(() => connections().filter(row => (protocol() === "all" || protocol() === row.protocol)
    && `${row.host} ${row.process} ${row.rule}`.toLowerCase().includes(query().trim().toLowerCase())).sort((left, right) => {
    const key = sort();
    const order = key === "host" ? left.host.localeCompare(right.host) : left[key] - right[key];
    return descending() ? -order : order;
  }));
  const logs = computed(() => entries().filter(entry => levels.indexOf(entry.level) >= levels.indexOf(level())
    && entry.message.toLowerCase().includes(logQuery().trim().toLowerCase())));
  let stop: (() => void) | undefined;
  let disposed = false;
  cleanup(() => { disposed = true; stop?.(); });
  async function load() {
    phase.set("loading");
    try {
      const snapshot = await api.listActivity();
      if (disposed) return;
      connections.set(snapshot.connections);
      samples.set(snapshot.samples);
      entries.set(snapshot.logs.map(entry => ({ ...entry, message: maskLog(entry.message) })));
      phase.set("ready");
      stop = api.subscribe((rows, arrived, history) => {
        connections.set(rows);
        samples.set(history);
        if (arrived.length) (paused() ? pending : entries).update(previous =>
          [...arrived.slice(-500).reverse().map(entry => ({ ...entry, message: maskLog(entry.message) })), ...previous].slice(0, 500));
      });
    } catch { phase.set("error"); }
  }
  void load();
  function togglePause() {
    if (paused()) {
      entries.set([...pending(), ...entries()].slice(0, 500));
      pending.set([]);
    }
    paused.set(!paused());
  }
  function clear() {
    const previous = entries();
    entries.set([]);
    feedback.show({ message: text("cleared"), undo: () => entries.update(current => [...current, ...previous].slice(0, 500)) });
  }
  const fail = () => feedback.show({ message: translate(language(), common.failed), error: true });
  async function close(row?: Connection) {
    const ids = row ? [row.id] : connections().map(item => item.id);
    try {
      if (!await confirmAction(language(), text(row ? "one" : "question"),
        `${row?.host ?? `${text("connections")} · ${ids.length}`}\n${text("impact")}`, text(row ? "close" : "closeAll"))) return;
      connections.set(await api.closeConnections(ids));
      selected.set(null);
      feedback.show({ message: text(row ? "closed" : "closedAll") });
    } catch { fail(); }
  }
  async function output(copy: boolean) {
    const content = logs().map(entry => `${entry.time} ${text(entry.level)} ${entry.message}`).join("\n");
    try {
      if (copy) {
        if (await Clipboard.writeText(content) === "failed") return fail();
      } else await api.exportLogs(content);
      feedback.show({ message: copy ? text("copied") : translate(language(), common.exported) });
    } catch { fail(); }
  }
  return { phase, load, feedback, text, connections, filtered, detail, selected, protocol, query, sort, descending,
    samples, logs, logQuery, level, paused, pending, togglePause, clear, close, output };
}

export const activityLogging = signal(false);
