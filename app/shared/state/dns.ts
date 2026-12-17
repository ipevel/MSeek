import { signal } from "nsh";

export type DnsMode = "fake-ip" | "redir-host";

export type DnsList = "overseas" | "domestic" | "nodes" | "bootstrap" | "filter";

export interface DnsSettings {
  mode: DnsMode;
  overseas: string[];
  domestic: string[];
  nodes: string[];
  bootstrap: string[];
  filter: string[];
}

export const dnsDefaults: DnsSettings = {
  mode: "fake-ip",
  overseas: ["https://dns.cloudflare.com/dns-query", "https://dns.google/dns-query"],
  domestic: ["https://dns.alidns.com/dns-query", "https://doh.pub/dns-query"],
  nodes: ["https://dns.alidns.com/dns-query", "https://doh.pub/dns-query"],
  bootstrap: ["223.5.5.5", "119.29.29.29"],
  filter: ["geosite:private", "+.lan", "+.local", "+.localhost", "+.msftconnecttest.com", "+.msftncsi.com",
    "time.*.com", "ntp.*.com", "+.pool.ntp.org", "+.stun.*.*", "+.stun.*.*.*"],
};

const copy = (value: DnsSettings): DnsSettings => JSON.parse(JSON.stringify(value)) as DnsSettings;
const ip = /^(\d{1,3}(\.\d{1,3}){3}|[0-9a-f:]+:[0-9a-f:]*)$/i;
const server = /^((https|tls|quic|udp|tcp):\/\/\S+|\d{1,3}(\.\d{1,3}){3}(:\d+)?|\[?[0-9a-f:]+:[0-9a-f:]*\]?)$/i;
const name = /^(geosite:[a-z0-9!@_-]+|[a-z0-9*+._-]+)$/i;

export function validEntry(list: DnsList, value: string) {
  const text = value.trim();
  if (!text) return false;
  return list === "bootstrap" ? ip.test(text) : list === "filter" ? name.test(text) : server.test(text);
}

export function createDns() {
  const value = signal(copy(dnsDefaults));
  const flushed = signal<"" | "cache" | "fake-ip">("");
  let timer: ReturnType<typeof setTimeout> | undefined;
  function flush(what: "cache" | "fake-ip") {
    flushed.set(what);
    clearTimeout(timer);
    timer = setTimeout(() => flushed.set(""), 2000);
  }
  return {
    value: () => value(),
    flushed: () => flushed(),
    setMode: (mode: DnsMode) => value.update(item => ({ ...item, mode })),
    put(list: DnsList, index: number | null, entry: string) {
      value.update(item => {
        const next = [...item[list]];
        if (index === null) next.push(entry.trim()); else next[index] = entry.trim();
        return { ...item, [list]: next };
      });
    },
    remove: (list: DnsList, index: number) => value.update(item => ({ ...item, [list]: item[list].filter((_, at) => at !== index) })),
    isDefault: () => JSON.stringify(value()) === JSON.stringify(dnsDefaults),
    reset: () => value.set(copy(dnsDefaults)),
    flushCache: () => flush("cache"),
    flushFakeIp: () => flush("fake-ip"),
  };
}

export const dnsStore = createDns();
