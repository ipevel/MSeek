import type { Platform } from "../../ui/skin";
import { traffic } from "./home";

export const levels = ["debug", "info", "warn", "errorLevel"] as const;
export type LogEntry = { id: number; time: string; level: typeof levels[number]; message: string };
export type Connection = {
  id: number; host: string; protocol: "TCP" | "UDP"; process: string; rule: string; route: string;
  source: string; target: string; rate: number; volume: number; up: number; duration: number; started: string;
};
export type Scenario = "ready" | "empty" | "error";

export function activityFixtures(platform: Platform, scenario: Scenario) {
  const browser = { macos: "Safari", linux: "Firefox", windows: "Edge", android: "Chrome" }[platform];
  const rows: [string, string, string, string, number, number, number][] = [
    ["video.example.com:443", "YouTube", "流媒体 → 香港 01", browser, 1200, 86400, 252],
    ["cdn.example.net:443", "国内常用", "直连", browser, 640, 12100, 48],
    ["api.example.com:443", "OpenAI", "美国 → 洛杉矶 01", "ChatGPT", 84, 4200, 123],
    ["stun.example.org:3478", "其他流量", "节点选择 → 东京 03", "Telegram", 6, 1100, 42],
    ["mail.example.com:993", "其他流量", "节点选择 → 东京 03", "Mail", 0, 52, 1925],
  ];
  let connections: Connection[] = scenario === "empty" ? [] : rows.map(([host, rule, route, process, rate, volume, duration], id) => ({
    id, host, rule, route, process, rate, volume, duration, protocol: id === 3 ? "UDP" : "TCP", up: 12 + id,
    started: new Date(38528000 - duration * 1000).toISOString().slice(11, 19),
    source: `192.168.1.12:${53122 + id}`, target: `203.0.113.${44 + id}:${host.split(":")[1]}`,
  }));
  const logs: LogEntry[] = scenario === "empty" ? [] : [
    { id: 4, time: "10:42:08", level: "info", message: "已连接 东京 03（Hysteria2），用时 1.8 秒" },
    { id: 3, time: "10:41:58", level: "warn", message: "东京 01 测速超时，已跳过" },
    { id: 2, time: "10:12:44", level: "errorLevel", message: "订阅「备用订阅」更新失败：HTTP 503，15 分钟后重试" },
    { id: 1, time: "10:12:40", level: "debug", message: "DNS cache hit" },
    { id: 0, time: "10:12:39", level: "debug", message: "https://example.org/subscription 密码：example" },
  ];
  let unavailable = scenario === "error";
  let tick = 0;
  const seconds = platform === "android" ? 60 : 40;
  let samples = Array.from({ length: seconds }, (_, index) => connections.length ? traffic.samples[index % traffic.samples.length] : { down: 0, up: 0 });
  return {
    async listActivity() {
      await new Promise<void>(resolve => setTimeout(resolve, 200));
      if (unavailable) {
        unavailable = false;
        throw new Error("unavailable");
      }
      return { connections, logs, samples };
    },
    subscribe(receive: (rows: Connection[], entries: LogEntry[], history: typeof samples) => void) {
      const timer = setInterval(() => {
        tick++;
        connections = connections.map(row => ({ ...row, duration: row.duration + 1, volume: row.volume + row.rate }));
        samples = [...samples.slice(1), connections.length ? traffic.samples[tick % traffic.samples.length] : { down: 0, up: 0 }];
        receive(connections, tick % 3 || !connections.length ? [] : [{ id: tick + 4, level: "info",
          time: new Date(38528000 + tick * 1000).toISOString().slice(11, 19), message: `TCP ${connections[0].host}` }], samples);
      }, 1000);
      return () => clearInterval(timer);
    },
    async closeConnections(ids: number[]) {
      connections = connections.filter(row => !ids.includes(row.id));
      return connections;
    },
    async exportLogs(text: string) { return { name: "mseek.log", text }; },
  };
}
