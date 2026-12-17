import { expect, open, test, type App, type Platform } from "nsh/test";

export const launch = (platform: Platform, params: Record<string, unknown> = {}) => open("./App.tsx", {
  platform, width: 1200, height: 820, locale: "zh-CN", clock: {}, colorScheme: "dark", host: { params: { samples: true, ...params } },
});

async function settings(platform: Platform, params: Record<string, unknown> = {}) {
  const app = await launch(platform, params);
  await app.press("label:设置");
  await app.clock!.runFor(600);
  return app;
}

const checked = (app: App, selector: string) => app.accessibility(selector)?.checked === "true";

export function settingsTests(platform: Platform) {
  test("settings: the page opens from the sidebar", async () => {
    const app = await settings(platform);
    expect(app.count("id:settings-page")).toBe(1);
  });

  test("settings: the switcher shows 通用, 连接 and 高级", async () => {
    const app = await settings(platform);
    await app.waitFor("id:settings-interface");
    await app.press("label:连接");
    await app.waitFor("id:settings-port");
    expect(app.shows("id:settings-interface")).toBe(false);
    await app.press("label:高级");
    await app.waitFor("id:settings-backup");
    expect(app.shows("id:settings-port")).toBe(false);
    await app.press("label:通用");
    await app.waitFor("id:settings-interface");
  });

  test("settings: a switch applies at once", async () => {
    const app = await settings(platform);
    expect(checked(app, "id:settings-login")).toBe(false);
    await app.press("id:settings-login");
    await app.waitUntil(() => checked(app, "id:settings-login"));
    await app.press("id:settings-login");
    await app.waitUntil(() => !checked(app, "id:settings-login"));
  });

  test("settings: choosing a language from its popup switches the app's language", async () => {
    const app = await settings(platform);
    await app.press("id:settings-language");
    await app.press("English");
    await app.waitFor("text:Interface");
    expect(app.shows("text:界面")).toBe(false);
    await app.press("id:settings-language");
    await app.press("简体中文");
    await app.waitFor("text:界面");
  });

  test("settings: IPv6 is automatic, IPv4 only or prefer IPv6, and the row explains the choice", async () => {
    const app = await settings(platform);
    await app.press("label:连接");
    await app.waitFor("id:settings-ip-stack");
    await app.waitFor("text:网络支持 IPv6 时才用 IPv6，两者都能用时优先 IPv4");
    await app.press("id:settings-ip-stack");
    await app.press("仅 IPv4");
    await app.waitFor("text:只用 IPv4：不解析 IPv6 地址，IPv6 连接立即拒绝");
    await app.press("id:settings-ip-stack");
    await app.press("优先 IPv6");
    await app.waitFor("text:网络支持 IPv6 时优先用 IPv6");
  });

  test("settings: the mixed port is checked before it is saved", async () => {
    const app = await settings(platform);
    await app.press("label:连接");
    await app.waitFor("id:settings-port");
    expect(app.value("id:settings-port")).toBe("7890");
    await app.clear("id:settings-port");
    await app.type("id:settings-port", "70000");
    await app.submit("id:settings-port");
    await app.waitFor("text:请输入 1–65535 之间的整数");
    await app.clear("id:settings-port");
    await app.submit("id:settings-port");
    await app.waitFor("text:请输入 1–65535 之间的整数");
    await app.type("id:settings-port", "8080");
    await app.submit("id:settings-port");
    await app.waitFor("text:请输入 1–65535 之间的整数", { state: "gone" });
    await app.press("label:通用");
    await app.press("label:连接");
    await app.waitFor("id:settings-port");
    expect(app.value("id:settings-port")).toBe("8080");
  });

  test("settings: DNS opens as a page, edits an entry in a dialog, and its crumb leads back", async () => {
    const app = await settings(platform);
    await app.press("label:连接");
    await app.press("id:settings-dns");
    await app.waitFor("id:settings-dns-page");
    await app.waitFor("text:境外域名");
    await app.press("label:添加到「引导 DNS」");
    await app.waitFor("id:settings-dns-entry");
    await app.type("label:IP 地址", "dns.example");
    await app.press("id:dialog-submit");
    await app.waitFor("text:只能填 IP 地址");
    await app.clear("label:IP 地址");
    await app.type("label:IP 地址", "1.1.1.1");
    await app.press("id:dialog-submit");
    await app.waitFor("id:settings-dns-entry", { state: "gone" });
    await app.waitFor("text:1.1.1.1");
    await app.press("id:settings-dns-page >> label:设置");
    await app.waitFor("id:settings-page");
    expect(app.shows("id:settings-port")).toBe(true);
  });

  test("settings: a sub-page row says its state and the page changes it", async () => {
    const app = await settings(platform);
    await app.press("label:连接");
    expect(app.shows("id:settings-udp >> text:开启")).toBe(true);
    await app.press("id:settings-udp");
    await app.waitFor("id:settings-udp-page");
    await app.press("id:settings-udp-forward");
    await app.press("id:settings-udp-page >> label:设置");
    await app.waitFor("id:settings-udp >> text:关闭");
  });

  test("settings: 组网 says how many networks are online and opens 规则's groups, where they are (D105)", async () => {
    const app = await settings(platform);
    await app.press("label:连接");
    expect(app.shows("id:settings-networks >> text:1 个在线")).toBe(true);
    await app.press("id:settings-networks");
    await app.clock!.runFor(600);
    expect(app.count("id:network-家里")).toBe(1);
    expect(app.count("id:exit-warp")).toBe(1);
  });

  test("settings: resetting all settings asks first, then puts them back", async () => {
    const app = await settings(platform);
    await app.press("id:settings-login");
    await app.waitUntil(() => checked(app, "id:settings-login"));
    await app.press("label:高级");
    await app.press("id:settings-reset");
    await app.waitFor("id:settings-reset-page");
    app.onDialog(() => "取消");
    await app.press("id:settings-reset-settings");
    await app.clock!.runFor(300);
    expect(app.shows("id:settings-reset-page")).toBe(true);
    const asked: string[] = [];
    app.onDialog(dialog => { asked.push(dialog.title ?? ""); return "还原"; });
    await app.press("id:settings-reset-settings");
    await app.waitFor("text:已还原所有设置");
    expect(asked).toEqual(["还原所有设置？"]);
    await app.waitFor("id:settings-page");
    await app.press("label:通用");
    await app.waitFor("id:settings-login");
    expect(checked(app, "id:settings-login")).toBe(false);
  });

  test("settings: 关于 MSeek copies a URL scheme and opens the release notes", async () => {
    const app = await settings(platform);
    await app.press("id:settings-open-about");
    await app.waitFor("id:settings-about");
    await app.press("label:复制 mseek://connect");
    await app.waitFor("text:已复制");
    expect(app.clipboard()).toBe("mseek://connect");
    await app.press("id:settings-about-notes");
    await app.waitFor("id:settings-notes");
    await app.waitFor("text:改善连接恢复与备份导入。");
    const back = (page: string, parent: string) => platform === "macos" ? "id:page-back" : `id:${page} >> label:${parent}`;
    await app.press(back("settings-notes", "关于 MSeek"));
    await app.waitFor("id:settings-about");
    await app.press(back("settings-about", "设置"));
    await app.waitFor("id:settings-page");
  });

  if (platform === "linux") test("settings: the primary menu opens 关于 MSeek", async () => {
    const app = await launch(platform);
    await app.clock!.runFor(600);
    await app.press("label:主菜单");
    await app.chooseMenuItem("关于 MSeek");
    await app.waitFor("id:settings-about");
  });

  test("settings: a backup opened with the app asks to merge or replace, on 高级", async () => {
    const app = await settings(platform, { restore: "/Users/someone/Downloads/mseek-2026-12-12.owbak" });
    await app.waitFor("id:settings-restore");
    await app.waitFor("text:mseek-2026-12-12.owbak");
    expect(app.shows("id:settings-backup")).toBe(true);
    await app.press("label:替换");
    app.onDialog(() => "替换");
    await app.press("id:dialog-submit");
    await app.waitFor("text:已恢复备份");
    expect(app.shows("id:settings-restore")).toBe(false);
  });
}
