import { expect, test } from "nsh/test";
import { createFixture } from "../shared/api/fixture";
import { useBusinessLayer } from "../shared/live";
import { createNetworks } from "../shared/state/networks";

const settle = (ms = 50) => new Promise<void>(resolve => setTimeout(resolve, ms));

test("WARP turned on while disconnected registers once the tunnel connects, not before", async () => {
  const base = createFixture();
  let registrations = 0;
  await useBusinessLayer({ ...base, Networks: { ...base.Networks, async registerWarp(via, protocol, reset) {
    registrations++;
    return base.Networks.registerWarp(via, protocol, reset);
  } } });
  const networks = createNetworks();
  await settle();
  const { via, protocol } = networks.warp();
  networks.setWarp({ enabled: true, via, protocol });
  await settle();
  expect(registrations).toBe(0);
  expect(networks.failure("warp")).toBe(null);
  expect(networks.warp().registered).toBe(undefined);
  await base.Tunnel.connect();
  for (let waited = 0; waited < 40 && !networks.warp().registered; waited++) await settle();
  expect(registrations > 0).toBe(true);
  expect(networks.warp().registered?.device).toBe("7c1e08");
});
