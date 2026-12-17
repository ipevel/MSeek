import { expect, open, test, type Platform } from "nsh/test";
import { activityWords } from "./strings";

const zh = activityWords.zh;

export const launch = (platform: Platform, params: Record<string, unknown> = {}) => open("./App.tsx", {
  platform, width: 1200, height: 820, locale: "zh-CN", clock: {}, colorScheme: "dark", host: { params: { samples: true, ...params } },
});

type App = Awaited<ReturnType<typeof launch>>;

async function live(platform: Platform, params: Record<string, unknown> = {}, ready = true) {
  const app = await launch(platform, params);
  await app.press("id:connect");
  await app.clock!.runFor(1200);
  await app.press("label:活动");
  await app.press("id:activity-recording");
  await app.clock!.runFor(400);
  if (ready) await app.waitFor("text:video.example.com:443");
  return app;
}

const order = (app: App, hosts: string[]) => hosts.map(host => app.texts().indexOf(host));

export function activityTests(platform: Platform) {
  test("activity: the page opens from the sidebar", async () => {
    const app = await launch(platform);
    await app.press("label:活动");
    await app.clock!.runFor(600);
    expect(app.count("id:activity-page")).toBe(1);
  });

  test("activity: says why nothing is recorded, turns recording on, and waits for a connection (D47)", async () => {
    const app = await launch(platform);
    await app.press("label:活动");
    expect(app.texts()).toContain(zh.offTitle);
    expect(app.count("id:activity-table")).toBe(0);
    expect(app.accessibility("id:activity-recording")?.checked).toBe("false");
    await app.press("id:activity-recording");
    await app.clock!.runFor(400);
    expect(app.shows("id:activity-offline")).toBe(true);
    await app.press(`label:${zh.connect}`);
    await app.clock!.runFor(1200);
    await app.waitFor("id:activity-table");
    expect(app.texts()).toContain("video.example.com:443");
    await app.press(`label:${zh.logs}`);
    await app.waitFor("text:东京 01 测速超时，已跳过");
  });

  test("activity: switches between 连接 and 日志", async () => {
    const app = await live(platform);
    expect(app.accessibility(`label:${zh.connectionsCount(5)}`)?.checked).toBe("true");
    await app.press(`label:${zh.logs}`);
    await app.waitFor("id:activity-log");
    expect(app.count("id:activity-table")).toBe(0);
    expect(app.texts()).toContain("已连接 东京 03（Hysteria2），用时 1.8 秒");
    await app.press(`label:${zh.connectionsCount(5)}`);
    await app.waitFor("id:activity-table");
    expect(app.count("id:activity-log")).toBe(0);
  });

  test("activity: searches, filters and sorts the connections", async () => {
    const app = await live(platform);
    await app.type("id:activity-search", "api");
    expect(app.texts()).toContain("api.example.com:443");
    expect(app.texts()).not.toContain("video.example.com:443");
    await app.clear("id:activity-search");
    await app.type("id:activity-search", "冰岛");
    await app.waitFor(`text:${zh.noMatch("冰岛")}`);
    await app.press(`text:${zh.clearSearch}`);
    await app.waitFor("text:video.example.com:443");
    await app.press("label:UDP");
    expect(app.texts()).toContain("stun.example.org:3478");
    expect(app.texts()).not.toContain("cdn.example.net:443");
    await app.press(`label:${zh.all}`);
    await app.press("id:activity-policy");
    expect(app.menu()?.map(item => item.label)).toContain("节点选择");
    await app.chooseMenuItem("节点选择");
    expect(app.texts()).toContain("mail.example.com:993");
    expect(app.texts()).not.toContain("video.example.com:443");
    await app.press("id:activity-policy");
    await app.chooseMenuItem(zh.allPolicies);
    const hosts = ["api.example.com:443", "cdn.example.net:443", "mail.example.com:993", "stun.example.org:3478", "video.example.com:443"];
    let at = order(app, hosts);
    expect(at[4] < at[1] && at[1] < at[0] && at[0] < at[3] && at[3] < at[2]).toBe(true);
    await app.press(`text:${platform === "macos" ? zh.host : zh.hostRule}`);
    at = order(app, hosts);
    expect([...at].sort((a, b) => a - b)).toEqual(at);
    await app.press(`text:${platform === "macos" ? zh.host : zh.hostRule}`);
    at = order(app, hosts);
    expect([...at].sort((a, b) => b - a)).toEqual(at);
  });

  test("activity: a selected connection shows its fields beside the table and keeps them as it updates", async () => {
    const app = await live(platform);
    expect(app.count("id:activity-detail")).toBe(0);
    await app.press("id:activity-table >> text:cdn.example.net:443");
    await app.waitFor("id:activity-detail");
    expect(app.texts()).toContain("192.168.1.12:53123");
    expect(app.texts()).toContain("203.0.113.45:443");
    await app.keyboard.press("down");
    await app.waitFor("text:192.168.1.12:53124");
    await app.clock!.runFor(3000);
    expect(app.texts()).toContain("192.168.1.12:53124");
    await app.press(`label:${zh.closeDetail}`);
    await app.waitFor("id:activity-detail", { state: "gone" });
  });

  test("activity: a narrow window opens a connection on a page of its own", async () => {
    const app = await live(platform);
    await app.setViewport(860, 700);
    await app.press("id:activity-table >> text:cdn.example.net:443");
    await app.waitFor("id:activity-connection-page");
    expect(app.texts()).toContain("192.168.1.12:53123");
    await app.press(`label:${zh.title} >> nth=1`);
    await app.waitFor("id:activity-page");
  });

  test("activity: closes one connection without asking, and all of them after asking", async () => {
    const app = await live(platform);
    await app.press(`label:${zh.closeOne("video.example.com:443")}`);
    await app.waitFor("text:video.example.com:443", { state: "gone" });
    expect(app.dialogs().length).toBe(0);
    expect(app.texts()).toContain(zh.closed("video.example.com:443"));
    await app.press("id:activity-table >> text:cdn.example.net:443");
    await app.press("id:activity-close");
    await app.waitFor("text:cdn.example.net:443", { state: "gone" });
    app.onDialog(() => null);
    await app.press("id:activity-close-all");
    expect(app.dialogs().at(-1)?.title).toBe(zh.closeAllTitle);
    expect(app.texts()).toContain("api.example.com:443");
    app.onDialog(dialog => dialog.title === zh.closeAllTitle ? zh.closeAll : null);
    await app.press("id:activity-close-all");
    await app.waitFor(`text:${zh.noneTitle}`);
    expect(app.texts()).toContain(zh.closedAll);
  });

  test("activity: a row's menu copies the host, closes it and adds a rule", async () => {
    const app = await live(platform);
    await app.rightClick("id:activity-table >> text:api.example.com:443");
    expect(app.menu()?.map(item => item.label)).toEqual([zh.copyHost, zh.close, zh.addRuleMenu]);
    await app.chooseMenuItem(zh.copyHost);
    expect(app.clipboard()).toBe("api.example.com");
    await app.rightClick("id:activity-table >> text:stun.example.org:3478");
    await app.chooseMenuItem(zh.close);
    await app.waitFor("text:stun.example.org:3478", { state: "gone" });
    await app.rightClick("id:activity-table >> text:mail.example.com:993");
    await app.chooseMenuItem(zh.addRuleMenu);
    await app.clock!.runFor(400);
    expect(app.accessibility("label:规则 >> nth=0")?.selected).toBe(true);
    expect(app.count("id:activity-page")).toBe(0);
    expect(app.count("text:mail.example.com")).toBeGreaterThan(0);
  });

  test("activity: 为这个域名添加规则 opens a new rule for the domain (D39)", async () => {
    const app = await live(platform);
    await app.press("id:activity-table >> text:video.example.com:443");
    await app.waitFor(`text:${zh.addRule}`);
    await app.press("id:activity-add-rule");
    await app.clock!.runFor(400);
    expect(app.accessibility("label:规则 >> nth=0")?.selected).toBe(true);
    expect(app.count("id:activity-page")).toBe(0);
    expect(app.count("text:video.example.com")).toBeGreaterThan(0);
  });

  test("activity: filters the log by level and pauses it", async () => {
    const app = await live(platform);
    await app.press(`label:${zh.logs}`);
    await app.waitFor("id:activity-log");
    expect(app.texts()).not.toContain("DNS cache hit");
    if (platform === "macos") {
      await app.press("id:activity-level");
      await app.chooseMenuItem(zh.levels.debug);
    } else {
      await app.press("id:activity-level");
      await app.press(`text:${zh.levels.debug}`);
    }
    await app.waitFor("text:DNS cache hit");
    expect(app.texts()).toContain("*** 密码=***");
    expect(app.texts().some(text => text.includes("example.org/subscription"))).toBe(false);
    await app.rightClick("text:DNS cache hit");
    await app.chooseMenuItem(zh.copyLine);
    expect(app.clipboard()).toBe(`10:12:40 ${zh.levels.debug} DNS cache hit`);
    const before = app.texts().filter(text => text.startsWith("TCP ")).length;
    await app.press(`label:${zh.pause}`);
    await app.clock!.runFor(3100);
    await app.waitFor("id:activity-paused");
    expect(app.texts().filter(text => text.startsWith("TCP ")).length).toBe(before);
    expect(app.texts().some(text => text.includes(zh.pending(1)))).toBe(true);
    await app.press(`id:activity-pause`);
    await app.waitFor("id:activity-paused", { state: "gone" });
    expect(app.texts().filter(text => text.startsWith("TCP ")).length).toBe(before + 1);
    await app.press("id:activity-export");
    await app.waitFor(`text:${zh.exported}`);
  });

  test("activity: clears the log after asking", async () => {
    const app = await live(platform);
    await app.press(`label:${zh.logs}`);
    await app.waitFor("id:activity-log");
    app.onDialog(() => null);
    await app.press("id:activity-clear");
    expect(app.dialogs().at(-1)?.title).toBe(zh.clearTitle);
    expect(app.texts()).toContain("东京 01 测速超时，已跳过");
    app.onDialog(dialog => dialog.title === zh.clearTitle ? zh.clear : null);
    await app.press("id:activity-clear");
    await app.waitFor(`text:${zh.noLogs}`);
    expect(app.texts()).not.toContain("东京 01 测速超时，已跳过");
  });

  test("activity: says when it can't read, and reads again", async () => {
    const app = await live(platform, { activity: "error" }, false);
    await app.waitFor("id:activity-error");
    await app.press(`text:${zh.retry}`);
    await app.clock!.runFor(400);
    await app.waitFor("text:video.example.com:443");
  });

  test("activity: a long list scrolls and keeps the keyboard and the reader's place", async () => {
    const app = await live(platform, { activity: "long" });
    expect(app.accessibility(`label:${zh.connectionsCount(400)}`)).not.toBe(null);
    expect(app.texts().filter(text => /^n\d+\./.test(text)).length).toBeLessThan(60);
    await app.press("id:activity-table >> text:video.example.com:443");
    await app.waitFor("text:192.168.1.12:50000");
    await app.scroll("id:activity-table", 3000);
    await app.clock!.runFor(3000);
    expect(app.count("id:activity-table >> text:video.example.com:443")).toBe(0);
    expect(app.texts()).toContain("192.168.1.12:50000");
    await app.keyboard.press("end");
    await app.waitUntil(() => !app.texts().includes("192.168.1.12:50000"));
  });
}
