import { expect, test } from "nsh/test";
import { createFixture } from "../shared/api/fixture";
import { createBusinessHome } from "../shared/home/business";
import { useBusinessLayer } from "../shared/live";

const settle = (ms = 50) => new Promise<void>(resolve => setTimeout(resolve, ms));

test("global mode tests the nodes and picks the fastest the first time, and leaves a chosen node alone", async () => {
  await useBusinessLayer(createFixture());
  const home = createBusinessHome();
  const now = () => home.groups().find(group => group.name === "GLOBAL")?.now;
  await settle();
  home.setMode("global");
  for (let waited = 0; waited < 40 && now() !== "Singapore"; waited++) await settle();
  expect(now()).toBe("Singapore");
  await home.selectIn("GLOBAL", "Tokyo");
  home.setMode("smart");
  for (let waited = 0; waited < 40 && now() !== undefined; waited++) await settle();
  home.setMode("global");
  await settle(300);
  expect(now()).toBe("Tokyo");
});
