import { expect, open, test } from "nsh/test";
import { cities, nodes } from "./fixtures/home";
import { phoneSubscriptionStrings } from "./strings/subscriptions";
import { homeStrings } from "./zh";

export function phoneTests(platform: "ios" | "android") {
  const zh = homeStrings.zh;
  const en = homeStrings.en;
  const sub = phoneSubscriptionStrings.zh;
  const launch = (locale = "zh-CN", params: Record<string, unknown> = {}) => open("./App.tsx", { platform, width: platform === "ios" ? 390 : 412, height: 844,
    safeArea: { top: platform === "ios" ? 54 : 24, bottom: platform === "ios" ? 34 : 24, left: 0, right: 0 },
    locale, clock: {}, colorScheme: "light", host: { params: { samples: true, ...params } } });

  test("globe pushes nodes; back and a global node return to the same home", async () => {
    const app = await launch();
    await app.press(`id:nodes`);
    await app.clock!.runFor(500);
    expect(app.texts()).toContain(zh.groups[0]);
    await app.back();
    await app.clock!.runFor(500);
    await app.press(`label:${zh.modes.global}`);
    await app.press(`id:nodes`);
    await app.clock!.runFor(500);
    expect(app.texts()).not.toContain("GLOBAL");
    expect(app.texts()).not.toContain(zh.groups[0]);
    await app.type(`label:${zh.search}`, cities[0]);
    await app.press(`text:${cities[0]} 01 >> nth=0`);
    await app.clock!.runFor(500);
    await app.back();
    await app.clock!.runFor(500);
    expect(app.texts()).toContain(`${cities[0]} 01`);
    expect(app.layout("id:connect")?.clipped).toBe(false);
  });

  test("modes and speed tests work whether or not connected (D25)", async () => {
    const app = await launch();
    for (const mode of Object.values(zh.modes)) expect(app.accessibility(`label:${mode}`)?.disabled).toBe(false);
    await app.press(`id:nodes`);
    await app.clock!.runFor(500);
    expect(app.accessibility(`label:${zh.test}`)?.disabled).not.toBe(true);
  });

  test("cancel, change mode, select a timeout and recover", async () => {
    const app = await launch();
    await app.press("id:connect");
    await app.press("id:connect");
    await app.clock!.runFor(1000);
    expect(app.texts()).toContain(zh.title.off);
    await app.press("id:connect");
    await app.clock!.runFor(1000);
    await app.press(`label:${zh.modes.global}`);
    await app.press(`id:nodes`);
    await app.clock!.runFor(500);
    await app.type(`label:${zh.search}`, cities[3]);
    await app.press(`text:${cities[3]} 01`);
    await app.clock!.runFor(500);
    await app.back();
    await app.clock!.runFor(1000);
    expect(app.texts().some(text => text.includes(zh.unreachable(`${cities[3]} 01`)))).toBe(true);
    expect(app.texts().some(text => text.includes(zh.noReply))).toBe(true);
  });

  test("the nodes page heads its list with mode, state, plan, groups and nodes, in Chinese and English", async () => {
    const app = await launch();
    await app.press("id:nodes");
    await app.clock!.runFor(500);
    expect(app.texts().some(text => /^智能 · 未连接 · 默认 · 5 个策略组 · \d+ 个节点$/.test(text))).toBe(true);
    await app.back();
    await app.clock!.runFor(500);
    await app.press("id:connect");
    await app.clock!.runFor(1000);
    await app.press(`label:${zh.modes.global}`);
    await app.press("id:nodes");
    await app.clock!.runFor(500);
    expect(app.texts().some(text => /^全局 · 已连接 · \d+ 个节点$/.test(text))).toBe(true);
    const english = await launch("en-US");
    await english.press("id:nodes");
    await english.clock!.runFor(500);
    expect(english.texts().some(text => /^Smart · Not connected · Default · 5 policy groups · \d+ nodes$/.test(text))).toBe(true);
  });

  test("the home follows the language: English on an English device", async () => {
    const app = await launch("en-US");
    await app.waitFor(`text:${en.action.off}`);
    expect(app.texts()).toContain(en.title.off);
    expect(app.texts()).not.toContain(zh.action.off);
  });

  test("a subscription's node keeps its edits on this device, is marked, and restores the subscription's settings", async () => {
    const app = await launch("zh-CN", { tab: 4 });
    await app.press(`label:${sub.expand} >> nth=0`);
    const info = `label:${nodes[0].name} ${zh.details} >> nth=0`;
    await app.press(info);
    await app.waitUntil(() => app.value(`label:${zh.serverRow}`) === "hk-01.example.net");
    expect(app.texts().some(text => text.startsWith("这个节点来自订阅「") && !text.startsWith("这个节点来自订阅「」"))).toBe(true);
    expect(app.shows(`label:${zh.deleteNode}`)).toBe(false);
    expect(app.shows(`label:${zh.restoreNode}`)).toBe(false);
    await app.clear(`label:${zh.serverRow}`);
    await app.type(`label:${zh.serverRow}`, "hk-edit.example.net");
    await app.press("id:save-node");
    await app.waitFor(`text:${nodes[0].protocol} · ${zh.editedNode}`);
    await app.press(info);
    await app.waitUntil(() => app.value(`label:${zh.serverRow}`) === "hk-edit.example.net");
    await app.press(`label:${zh.restoreNode}`);
    await app.press(`label:${zh.restoreNodeTitle(nodes[0].name)} >> label:${zh.restoreAction}`);
    await app.waitFor(`text:${nodes[0].protocol} · ${zh.editedNode}`, { state: "gone" });
    await app.press(info);
    await app.waitUntil(() => app.value(`label:${zh.serverRow}`) === "hk-01.example.net");
  });

  test("a node added by hand by its protocol opens for editing, saves and deletes after asking", async () => {
    const app = await launch("zh-CN", { tab: 4 });
    await app.press(`label:${sub.add}`);
    await app.press("text:Trojan");
    await app.type(`label:${zh.nameRow}`, "家里");
    await app.type(`label:${zh.serverRow}`, "home.example.net");
    await app.type("label:密码", "example-password");
    await app.press("id:save-node");
    await app.waitFor(`label:${zh.manualSource}`);
    await app.press(`label:${zh.manualSource} >> label:${sub.expand}`);
    await app.press(`label:家里 ${zh.details}`);
    await app.waitUntil(() => app.value(`label:${zh.serverRow}`) === "home.example.net");
    expect(app.enabled("id:save-node")).toBe(false);
    await app.clear(`label:${zh.nameRow}`);
    await app.type(`label:${zh.nameRow}`, "家里 2");
    await app.press("id:save-node");
    await app.press(`label:家里 2 ${zh.details}`);
    await app.press(`label:${zh.deleteNode}`);
    await app.press(`label:${zh.deleteNodeTitle("家里 2")} >> label:${zh.deleteNode}`);
    await app.waitFor(`label:${zh.manualSource}`, { state: "gone" });
  });

  test("IPv6 is chosen from automatic, IPv4 only and prefer IPv6, and the group note explains the choice", async () => {
    const app = await launch("zh-CN", { tab: 5 });
    await app.waitFor("text:网络支持 IPv6 时才用 IPv6，两者都能用时优先 IPv4。");
    await app.press("text:IPv6");
    await app.press("text:仅 IPv4");
    await app.waitFor("text:只用 IPv4：不解析 IPv6 地址，IPv6 连接立即拒绝。");
    await app.press("text:IPv6");
    await app.press("text:优先 IPv6");
    await app.waitFor("text:网络支持 IPv6 时优先用 IPv6。");
  });

  test("a new plan starts from the chosen source, named after it until a name is typed; a blank plan keeps one rule", async () => {
    const app = await launch("zh-CN", { tab: 1 });
    await app.press("label:新建方案…");
    await app.press("text:基于");
    await app.press("text:Clash 配置");
    await app.waitUntil(() => app.value("label:方案名称") === "Clash 配置 副本");
    await app.press("text:基于");
    await app.press("text:空白方案");
    await app.waitUntil(() => app.value("label:方案名称") === "");
    await app.type("label:方案名称", "从零开始");
    await app.press("id:save-plan");
    await app.press("label:从零开始 编辑");
    await app.waitFor("text:规则 · 1 条");
  });

  test("a provider's current plan updates now, and its automatic updates switch off with their interval", async () => {
    const app = await launch("zh-CN", { tab: 4 });
    await app.press("label:user@example.com >> nth=0");
    await app.waitFor("id:plan-update");
    await app.waitFor("text:2小时前");
    await app.press("id:plan-update");
    await app.waitFor("text:刚刚");
    await app.press("text:更新间隔");
    await app.press("text:每天");
    await app.waitFor("text:自动更新每 24 小时一次。");
    if (platform === "ios") return;
    await app.press("label:自动更新");
    await app.waitFor("text:更新间隔", { state: "gone" });
  });

  test("without the samples the app starts empty and offers a way in", async () => {
    const app = await open("./App.tsx", { platform, width: 390, height: 844, locale: "zh-CN", clock: {} });
    await app.waitFor(`text:${zh.firstTitle}`);
    expect(app.shows("id:sign-in")).toBe(true);
    expect(app.shows("id:import")).toBe(true);
  });

  for (const width of platform === "ios" ? [390, 1024] : [412]) {
    test(`without the samples, the home's way in at ${width} wide adds a subscription and opens the providers`, async () => {
      const empty = () => open("./App.tsx", { platform, width, height: width > 500 ? 1366 : 844, locale: "zh-CN", clock: {} });
      let app = await empty();
      await app.waitFor(`text:${zh.firstTitle}`);
      await app.press("id:import");
      await app.waitFor("text:Trojan");
      app = await empty();
      await app.waitFor(`text:${zh.firstTitle}`);
      await app.press("id:sign-in");
      await app.waitFor("text:列表在线获取，新服务商不用更新 App；没有标志的服务商显示名称首字");
    });
  }
}
