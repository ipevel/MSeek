import { signal } from "nsh";
import { createFixture } from "../api/fixture";
import type { DesktopBusiness, MeshNetwork } from "./business";

export async function createDesktopFixture(params: Record<string, unknown> = {}): Promise<DesktopBusiness> {
  const base = createFixture();
  const state = await base.Tunnel.state();
  const panel = await base.Home.panel();
  const tray = signal(true);
  let serviceRunning = true;
  let reports = await base.About.crashReports();
  const running = () => state().phase === "connected";
  const route = () => panel().groups[0];
  const signedIn = signal(params.meshLogin !== true);
  let nodesFail = params.nodesFailOnce === true;
  let refuseIpv4 = params.refuseIpv4Once === true;
  let tunnelRefusals = typeof params.tunnelRefusals === "number" ? params.tunnelRefusals : 0;
  const readOnly = params.nodesReadOnly === true;
  const mesh = (): MeshNetwork[] => !running() ? [] : signedIn()
    ? [{ name: "家里", id: "home", kind: "Tailscale", state: "online", loginUrl: "", addresses: ["100.101.102.103"], peerCount: 3, nodeId: "", networkName: "", error: "" }]
    : [{ name: "家里", id: "home", kind: "Tailscale", state: "needsLogin", loginUrl: "https://login.example.org/a", addresses: [], peerCount: 0, nodeId: "", networkName: "", error: "" }];
  const api: DesktopBusiness = {
    ...base,
    About: { ...base.About, async crashReports() { return reports; } },
    Desktop: {
      async open() {},
      async service(action) {
        if (action !== "status") serviceRunning = action === "enable" || action === "restart";
        return serviceRunning;
      },
      async clearReports() { reports = []; },
      async versions() { return base.About.versions(); },
      async tray() { return base.Desktop!.tray(); },
      setTrayAvailable: available => tray.set(available),
      closeRequested: () => tray() ? base.Desktop!.closeRequested() : "quit",
      launchedAtLogin: false,
    },
    Routing: {
      async rules() {
        if (!running()) return [];
        const target = route()?.name ?? "Proxy";
        return [{ kind: "DomainSuffix", payload: "example.org", target }, { kind: "IPCIDR", payload: "10.0.0.0/8", target: "DIRECT" }, { kind: "Match", payload: "", target }];
      },
      async test(host) {
        const target = route()?.name ?? "Proxy";
        const index = /(^|\.)example\.org$/.test(host) ? 0 : /^10\./.test(host) ? 1 : 2;
        return { matched: index < 2, index, kind: ["DomainSuffix", "IPCIDR", "Match"][index], payload: "", target: index === 1 ? "DIRECT" : target,
          chain: index === 1 ? ["DIRECT"] : [target, route()?.now ?? ""], resolvedIp: "" };
      },
    },
    Settings: {
      ...base.Settings,
      async update(patch) {
        if (tunnelRefusals > 0 && patch.tunnelSettings != null) {
          tunnelRefusals--;
          throw { code: "unavailable", message: "tunnel unavailable", retryable: true };
        }
        if (!refuseIpv4 || patch.tunnelSettings == null || JSON.parse(patch.tunnelSettings).ipStack !== "ipv4") return base.Settings.update(patch);
        refuseIpv4 = false;
        throw { code: "engine", message: "reload refused", retryable: false };
      },
    },
    Profiles: {
      ...base.Profiles,
      async nodes(id) {
        if (!nodesFail) return (await base.Profiles.nodes(id)).map(node => readOnly ? { ...node, editable: false } : node);
        nodesFail = false;
        throw { code: "io", message: "profile unreadable", retryable: true };
      },
    },
    Networks: {
      ...base.Networks,
      async status() { return mesh(); },
      async login(name) { signedIn.set(true); return `https://login.example.org/${encodeURIComponent(name)}`; },
    },
  };
  if (params.networks === true) await base.Settings.update({ networkSettings: JSON.stringify({ networks: [{ id: "network-1", kind: "tailscale", name: "家里", enabled: true }] }) });
  if (params.connected === true) await api.Tunnel.connect();
  if (params.empty === true) await api.Accounts.signOut("example");
  return api;
}
