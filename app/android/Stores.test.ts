import { expect, test } from "nsh/test";
import { createPerApp } from "../shared/state/apps";
import { createTunnel, tunnelFrom } from "../shared/state/tunnel";

test("without a host, VPN permission uses the preview transition", async () => {
  const tunnel = createTunnel();
  expect(tunnel.tileResult()).toBe(null);
  expect(tunnel.profile()).toBe("installed");
  tunnel.allow();
  expect(tunnel.profile()).toBe("installing");
  await new Promise<void>(resolve => setTimeout(resolve, 1250));
  expect(tunnel.profile()).toBe("installed");
});

test("the IPv6 choice is read from ipStack, and the old switch maps on to automatic or IPv4 only", () => {
  expect(tunnelFrom({}).ipStack).toBe("auto");
  expect(tunnelFrom({ ipv6: true }).ipStack).toBe("auto");
  expect(tunnelFrom({ ipv6: false }).ipStack).toBe("ipv4");
  expect(tunnelFrom({ ipv6: false, ipStack: "prefer-ipv6" }).ipStack).toBe("prefer-ipv6");
  expect(tunnelFrom({ ipStack: "ipv6-only" }).ipStack).toBe("auto");
  expect("ipv6" in tunnelFrom({ ipv6: true })).toBe(false);
});

test("without a host, sample apps respect the system filter and reset", () => {
  const store = createPerApp();
  expect(store.apps().map(app => app.name)).toContain("Chrome");
  expect(store.apps().some(app => app.system)).toBe(false);
  store.showSystem(true);
  expect(store.apps().map(app => app.name)).toContain("Settings");
  store.setMode("only");
  store.toggle("com.android.chrome");
  expect(store.picked()).toContain("com.android.chrome");
  store.reset();
  expect(store.mode()).toBe("all");
  expect(store.picked().length).toBe(0);
  expect(store.system()).toBe(false);
});
