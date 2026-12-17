import { host, platform, signal } from "nsh";
import { keepInSettings, secretKeeper } from "../live";

export type OnDemandMode = "off" | "always" | "rules";
export type OnDemandNetwork = "any" | "wifi" | "cellular" | "ethernet";
export type OnDemandAction = "connect" | "disconnect" | "ignore";

export interface OnDemandRule {
  id: string;
  network: OnDemandNetwork;
  ssids: string[];
  action: OnDemandAction;
}

export interface FrontProxy { enabled: boolean; type: "http" | "socks5"; server: string; port: number; user: string; password: string }

export interface ProxySettings {
  compat: boolean;
  localType: "http" | "socks5";
  localPort: number;
  localAddress: string;
  front: FrontProxy;
  share: boolean;
  httpPort: number;
  socksPort: number;
  user: string;
  password: string;
}

export type TlsLibrary = "rustls" | "network";

export interface TcpSettings {
  tls: TlsLibrary;
  fingerprint: string;
  readSize: number;
  fastOpen: boolean;
  timeout: number;
  keepAlive: number;
}

export interface UdpSettings {
  forward: boolean;
  blockStun: boolean;
  ports: string;
  blockQuic: boolean;
  timeout: number;
  unsupported: "direct" | "reject";
}

export type IpStack = "auto" | "ipv4" | "prefer-ipv6";
export const ipStacks: readonly IpStack[] = ["auto", "ipv4", "prefer-ipv6"];

export interface TunnelSettings {
  onDemand: OnDemandMode;
  rules: OnDemandRule[];
  includeAll: boolean;
  enforceRoutes: boolean;
  fakeIpRange: string;
  excludeLocal: boolean;
  excludeAPNs: boolean;
  excludeCellular: boolean;
  ipStack: IpStack;
  disconnectOnSleep: boolean;
  notifyDisconnect: boolean;
  proxy: ProxySettings;
  tcp: TcpSettings;
  udp: UdpSettings;
}

export const tunnelDefaults: TunnelSettings = {
  onDemand: "off",
  rules: [
    { id: "home", network: "wifi", ssids: ["Home"], action: "disconnect" },
    { id: "wifi", network: "wifi", ssids: [], action: "connect" },
    { id: "cellular", network: "cellular", ssids: [], action: "connect" },
  ],
  includeAll: false,
  enforceRoutes: false,
  fakeIpRange: "198.18.0.0/16",
  excludeLocal: true,
  excludeAPNs: true,
  excludeCellular: true,
  ipStack: "auto",
  disconnectOnSleep: false,
  notifyDisconnect: true,
  proxy: { compat: false, localType: "http", localPort: 1082, localAddress: "127.0.0.1",
    front: { enabled: false, type: "socks5", server: "", port: 1080, user: "", password: "" },
    share: false, httpPort: 7890, socksPort: 7891, user: "", password: "" },
  tcp: { tls: "rustls", fingerprint: "safari26", readSize: 4096, fastOpen: true, timeout: 10, keepAlive: 30 },
  udp: { forward: true, blockStun: false, ports: "", blockQuic: false, timeout: 30, unsupported: "direct" },
};

const copy = (value: TunnelSettings): TunnelSettings => JSON.parse(JSON.stringify(value)) as TunnelSettings;

export function tunnelFrom(stored: Record<string, unknown>): TunnelSettings {
  const base = copy(tunnelDefaults);
  const same = (value: unknown, like: unknown) => value !== undefined && value !== null && typeof value === typeof like && Array.isArray(value) === Array.isArray(like);
  const section = <T extends object>(like: T, value: unknown): T => {
    if (!value || typeof value !== "object") return like;
    const out = { ...like } as Record<string, unknown>;
    for (const [key, item] of Object.entries(value as Record<string, unknown>)) {
      const old = out[key];
      if (old && typeof old === "object" && !Array.isArray(old)) out[key] = section(old as object, item);
      else if (same(item, old)) out[key] = item;
    }
    return out as T;
  };
  const merged = section(base, stored);
  merged.rules = Array.isArray(stored.rules) ? (stored.rules as OnDemandRule[]).filter(rule => rule && typeof rule.id === "string") : base.rules;
  merged.ipStack = ipStacks.includes(stored.ipStack as IpStack) ? stored.ipStack as IpStack
    : typeof stored.ipv6 === "boolean" ? stored.ipv6 ? "auto" : "ipv4" : base.ipStack;
  return merged;
}

export type VpnProfile = "installed" | "installing" | "missing";
type TileResult = "added" | "present" | "dismissed" | "failed" | "unsupported";

const secretKeys = { share: "tunnel.proxy.password", front: "tunnel.front.password" } as const;
const withoutSecrets = (value: TunnelSettings): TunnelSettings =>
  ({ ...value, proxy: { ...value.proxy, password: "", front: { ...value.proxy.front, password: "" } } });

export function createTunnel() {
  const value = signal(copy(tunnelDefaults));
  const secrets = secretKeeper(() => ({ [secretKeys.share]: value().proxy.password, [secretKeys.front]: value().proxy.front.password }));
  keepInSettings("tunnelSettings", () => withoutSecrets(value()), stored => {
    value.set(tunnelFrom(stored));
    void secrets.read(Object.values(secretKeys)).then(kept => {
      value.update(item => ({ ...item, proxy: { ...item.proxy, password: kept[secretKeys.share] ?? item.proxy.password,
        front: { ...item.proxy.front, password: kept[secretKeys.front] ?? item.proxy.front.password } } }));
      secrets.track(kept);
    });
  });
  const androidHost = platform.os === "android" && host.available();
  const profile = signal<VpnProfile>(androidHost ? "missing" : "installed");
  const tileResult = signal<TileResult | null>(null);
  if (androidHost) {
    host.on<{ state: "allowed" | "denied" }>("vpn-permission", data => profile.set(data.state === "allowed" ? "installed" : "missing"));
    host.on<{ result: TileResult }>("qs-tile", data => tileResult.set(data.result));
  }
  let made = 0;
  return {
    value: () => value(),
    profile: () => profile(),
    tileResult: () => tileResult(),
    reinstall() {
      profile.set("installing");
      if (host.available()) host.post("vpn-reinstall");
      setTimeout(() => profile.set("installed"), 1200);
    },
    allow() {
      profile.set("installing");
      if (androidHost) host.post("vpn-permission");
      else setTimeout(() => profile.set("installed"), 1200);
    },
    openSystemSettings() {
      if (host.available()) host.post("vpn-settings");
    },
    set: (patch: Partial<TunnelSettings>) => value.update(item => ({ ...item, ...patch })),
    setProxy: (patch: Partial<ProxySettings>) => value.update(item => ({ ...item, proxy: { ...item.proxy, ...patch } })),
    setFront: (patch: Partial<FrontProxy>) => value.update(item => ({ ...item, proxy: { ...item.proxy, front: { ...item.proxy.front, ...patch } } })),
    setTcp: (patch: Partial<TcpSettings>) => value.update(item => ({ ...item, tcp: { ...item.tcp, ...patch } })),
    setUdp: (patch: Partial<UdpSettings>) => value.update(item => ({ ...item, udp: { ...item.udp, ...patch } })),
    reset: () => value.update(item => ({ ...copy(tunnelDefaults), rules: item.rules })),
    putRule(index: number | null, rule: Omit<OnDemandRule, "id">) {
      value.update(item => {
        const rules = [...item.rules];
        let id = `rule-${++made}`;
        while (rules.some(item => item.id === id)) id = `rule-${++made}`;
        if (index === null) rules.push({ ...rule, id });
        else rules[index] = { ...rule, id: rules[index].id };
        return { ...item, rules };
      });
    },
    removeRule: (index: number) => value.update(item => ({ ...item, rules: item.rules.filter((_, at) => at !== index) })),
    moveRule(from: number, to: number) {
      value.update(item => {
        const rules = [...item.rules];
        const [moved] = rules.splice(from, 1);
        rules.splice(to, 0, moved);
        return { ...item, rules };
      });
    },
  };
}

export const tunnelStore = createTunnel();
