import { expect, open, test, type Platform } from "nsh/test";
import { activityWords } from "./activity/strings";

const launch = (platform: Platform, params: Record<string, unknown> = {}) => open("./Fixture.tsx", {
  platform, width: 1200, height: 820, locale: "zh-CN", clock: {}, colorScheme: "light", host: { params },
});
const label = (app: Awaited<ReturnType<typeof launch>>, selector: string) => app.accessibility(selector)?.label ?? "";
const nameOf = (app: Awaited<ReturnType<typeof launch>>, selector: string) => app.accessibility(selector)?.name ?? "";

export function liveTests(platform: Platform) {
  test("live: the home connects through the business layer and 规则 lists the subscription's plan beside 默认 (D189)", async () => {
    const app = await launch(platform);
    await app.clock!.runFor(600);
    expect(app.count("id:first-use")).toBe(0);
    await app.press("id:connect");
    await app.clock!.runFor(1200);
    await app.press("label:规则");
    await app.clock!.runFor(600);
    expect(label(app, "id:plan-default")).toContain("当前");
    expect(label(app, "id:plan-demo-rules")).toContain("订阅");
    await app.press("id:plan-demo-rules");
    await app.clock!.runFor(300);
    expect(app.count("text:DOMAIN-SUFFIX,example.org")).toBe(1);
    expect(app.count("text:MATCH")).toBeGreaterThan(0);
    expect(app.count("id:rules-add")).toBe(0);
    await app.type("id:rule-tester", "www.example.org");
    await app.clock!.runFor(600);
    expect(app.texts().some(text => text.startsWith("www.example.org 匹配第 1 条"))).toBe(true);
    await app.clear("id:rule-tester");
    await app.type("id:rule-tester", "10.1.2.3");
    await app.clock!.runFor(600);
    expect(app.texts().some(text => text.startsWith("10.1.2.3 匹配第 2 条") && text.endsWith("DIRECT"))).toBe(true);
    await app.press("label:策略组 1");
    await app.clock!.runFor(400);
    expect(app.texts()).toContain("Proxy");
  });

  test("live: disconnected, the subscription's plan lists its rules all the same (D189)", async () => {
    const app = await launch(platform);
    await app.clock!.runFor(600);
    await app.press("label:规则");
    await app.clock!.runFor(600);
    await app.press("id:plan-demo-rules");
    await app.clock!.runFor(300);
    expect(app.count("text:DOMAIN-SUFFIX,example.org")).toBe(1);
    await app.type("id:rule-tester", "www.example.org");
    await app.clock!.runFor(600);
    expect(app.texts().some(text => text.startsWith("www.example.org 匹配第 1 条"))).toBe(true);
  });

  test("live: 组网 says what the kernel reports, and nothing while it doesn't run (D164)", async () => {
    const app = await launch(platform, { networks: true });
    await app.clock!.runFor(600);
    await app.press("label:规则 >> nth=0");
    await app.clock!.runFor(400);
    await app.press("label:策略组 27");
    await app.clock!.runFor(400);
    expect(label(app, "id:network-家里")).toContain("已停用");
    await app.press("label:首页 >> nth=0");
    await app.press("id:connect");
    await app.clock!.runFor(6000);
    await app.press("label:规则 >> nth=0");
    await app.clock!.runFor(400);
    expect(label(app, "id:network-家里")).toContain("在线");
    expect(label(app, "id:network-家里")).toContain("100.101.102.103");
  });

  test("live: a 组网 network waiting for its sign-in offers it, and goes online once signed in (D164)", async () => {
    const app = await launch(platform, { networks: true, meshLogin: true, connected: true });
    await app.clock!.runFor(600);
    await app.press("label:规则 >> nth=0");
    await app.clock!.runFor(400);
    await app.press("label:策略组 27");
    await app.clock!.runFor(5600);
    expect(label(app, "id:network-家里")).toContain("等待登录");
    await app.press("id:network-家里-action");
    await app.clock!.runFor(5600);
    expect(label(app, "id:network-家里")).toContain("在线");
    expect(app.count("id:network-家里-action")).toBe(0);
  });

  test("live: 活动 lists the business layer's connections and log", async () => {
    const app = await launch(platform, { connected: true });
    await app.clock!.runFor(600);
    await app.press("label:活动");
    await app.press("id:activity-recording");
    await app.clock!.runFor(600);
    await app.waitFor("text:example.org");
    expect(app.count("id:activity-table")).toBe(1);
    await app.press(`label:${activityWords.zh.logs}`);
    await app.clock!.runFor(400);
    expect(app.texts().some(text => text.includes("Connected"))).toBe(true);
    expect(app.texts()).not.toContain(activityWords.zh.offTitle);
  });

  test("live: a subscription's node lists disconnected, keeps its edit through connecting and an update, and restores", async () => {
    const app = await launch(platform);
    await app.clock!.runFor(600);
    await app.press("label:订阅 >> nth=0");
    await app.waitFor("id:plan-example.org-1-nodes");
    await app.press("id:plan-example.org-1-nodes");
    const row = "id:node-provider:demo-0";
    await app.waitFor(row);
    expect(app.count("id:node-provider:demo-1")).toBe(1);
    await app.press(row);
    await app.waitUntil(() => app.value("id:node-server") === "jp-1.example.net");
    await app.clear("id:node-server");
    await app.type("id:node-server", "jp-edit.example.net");
    await app.press("id:save-node");
    await app.waitUntil(() => nameOf(app, row).includes("已修改"));
    await app.press("label:首页 >> nth=0");
    await app.press("id:connect");
    await app.clock!.runFor(1200);
    await app.press("label:订阅 >> nth=0");
    await app.waitFor("id:subscriptions-page");
    await app.press("id:update-all");
    await app.clock!.runFor(1200);
    await app.press("id:plan-example.org-1-nodes");
    await app.waitFor(row);
    expect(nameOf(app, row)).toContain("已修改");
    await app.press(row);
    await app.waitUntil(() => app.value("id:node-server") === "jp-edit.example.net");
    app.onDialog(() => "还原");
    await app.press("id:restore-node");
    await app.waitFor("text:已还原为订阅中的设置");
    await app.waitUntil(() => !nameOf(app, row).includes("已修改"));
    await app.press(row);
    await app.waitUntil(() => app.value("id:node-server") === "jp-1.example.net");
  });

  test("live: a subscription's nodes that could not be read are read again when the subscriptions change", async () => {
    const app = await launch(platform, { nodesFailOnce: true });
    await app.clock!.runFor(600);
    await app.press("label:订阅 >> nth=0");
    await app.waitFor("id:plan-example.org-1-nodes");
    await app.press("id:plan-example.org-1-nodes");
    await app.clock!.runFor(300);
    expect(app.count("id:node-provider:demo-0")).toBe(0);
    await app.press("id:update-all");
    await app.clock!.runFor(1200);
    await app.waitFor("id:node-provider:demo-0");
  });

  test("live: a subscription whose nodes cannot be edited lists them without a node page to open", async () => {
    const app = await launch(platform, { nodesReadOnly: true });
    await app.clock!.runFor(600);
    await app.press("label:订阅 >> nth=0");
    await app.waitFor("id:plan-example.org-1-nodes");
    await app.press("id:plan-example.org-1-nodes");
    await app.waitFor("id:node-provider:demo-0");
    const opened = await app.press("id:node-provider:demo-0").then(() => true, () => false);
    await app.clock!.runFor(300);
    expect(opened).toBe(false);
    expect(app.count("id:node-server")).toBe(0);
    expect(app.count("id:node-provider:demo-0")).toBe(1);
  });

  test("live: an IP stack the business layer refuses goes back to the saved choice", async () => {
    const app = await launch(platform, { refuseIpv4Once: true });
    await app.clock!.runFor(600);
    await app.press("label:设置");
    await app.press("label:连接");
    await app.waitFor("id:settings-ip-stack");
    await app.press("id:settings-ip-stack");
    await app.press("仅 IPv4");
    await app.clock!.runFor(300);
    expect(app.count("text:只用 IPv4：不解析 IPv6 地址，IPv6 连接立即拒绝")).toBe(0);
    expect(app.count("text:网络支持 IPv6 时才用 IPv6，两者都能用时优先 IPv4")).toBe(1);
    await app.press("id:settings-ip-stack");
    await app.press("仅 IPv4");
    await app.waitFor("text:只用 IPv4：不解析 IPv6 地址，IPv6 连接立即拒绝");
  });

  test("live: a setting the business layer keeps refusing is written once per change, not again and again", async () => {
    const app = await launch(platform, { tunnelRefusals: 3 });
    await app.clock!.runFor(600);
    await app.press("label:设置");
    await app.press("label:连接");
    await app.waitFor("id:settings-ip-stack");
    for (let refused = 0; refused < 2; refused++) {
      await app.press("id:settings-ip-stack");
      await app.press("仅 IPv4");
      await app.clock!.runFor(300);
      expect(app.count("text:只用 IPv4：不解析 IPv6 地址，IPv6 连接立即拒绝")).toBe(0);
    }
    await app.press("id:settings-ip-stack");
    await app.press("仅 IPv4");
    await app.waitFor("text:只用 IPv4：不解析 IPv6 地址，IPv6 连接立即拒绝");
  });

  test("live: a provider's plan downloads again on its update, and keeps its automatic updates in the business layer", async () => {
    const app = await launch(platform);
    await app.clock!.runFor(600);
    await app.press("label:订阅 >> nth=0");
    await app.waitFor("id:account-example.org");
    await app.press("id:account-example.org");
    await app.waitUntil(() => app.texts().some(text => /^720\ds ago$/.test(text)));
    await app.press("id:provider-update");
    await app.waitUntil(() => app.texts().some(text => /^\d{1,2}s ago$/.test(text)));
    await app.waitFor("id:provider-interval >> text:每天");
    await app.press("id:provider-interval");
    await app.press("role:option[每 6 小时]");
    await app.waitFor("id:provider-interval >> text:每 6 小时");
    await app.press("id:provider-auto");
    await app.waitFor("id:provider-interval", { state: "gone" });
  });

  test("live: 设置 keeps the close behaviour in the business layer and says what the desktop can't do yet", async () => {
    const app = await launch(platform);
    await app.clock!.runFor(600);
    await app.press("label:设置");
    await app.clock!.runFor(800);
    if (platform === "macos") {
      expect(app.texts()).toContain("服务运行中");
      expect(app.texts()).toContain("fixture");
    } else expect(app.texts().some(text => text.includes("内核 fixture"))).toBe(true);
    if (platform === "linux") {
      expect(app.accessibility("id:settings-background")?.checked).toBe("true");
      await app.press("id:settings-background");
    } else {
      await app.press("id:settings-closing");
      await app.press("退出 MSeek");
    }
    await app.clock!.runFor(600);
    const tray = app.accessibility("id:settings-tray")?.checked;
    await app.press("id:settings-tray");
    await app.clock!.runFor(600);
    expect(app.accessibility("id:settings-tray")?.checked).toBe(tray === "true" ? "false" : "true");
    if (platform === "linux") expect(app.accessibility("id:settings-background")?.checked).toBe("false");
    else expect(app.texts()).toContain("退出 MSeek");
  });

  test("live: 全局 first tests and picks the fastest node, then keeps the node chosen; the list names mode, state, plan and counts", async () => {
    const app = await launch(platform);
    await app.clock!.runFor(600);
    expect(app.texts()).toContain("智能 · 未连接 · 默认 · 1 个策略组 · 2 个节点");
    await app.press("id:connect");
    await app.clock!.runFor(1200);
    expect(app.texts()).toContain("智能 · 已连接 · 默认 · 1 个策略组 · 2 个节点");
    await app.press("label:全局");
    await app.clock!.runFor(1200);
    expect(app.texts()).toContain("全局 · 已连接 · 2 个节点");
    expect(app.accessibility("label:Singapore，Proxy，64 ms")?.selected).toBe(true);
    await app.press("label:Tokyo，Proxy，147 ms");
    await app.clock!.runFor(600);
    await app.press("label:智能");
    await app.clock!.runFor(600);
    await app.press("label:全局");
    await app.clock!.runFor(1200);
    expect(app.accessibility("label:Tokyo，Proxy，147 ms")?.selected).toBe(true);
    await app.press("label:直连");
    await app.clock!.runFor(600);
    expect(app.texts()).toContain("直连 · 已连接");
  });
}
