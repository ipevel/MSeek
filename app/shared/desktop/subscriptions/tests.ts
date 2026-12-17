import { expect, open, test, type App, type Platform } from "nsh/test";

export const launch = (platform: Platform, params: Record<string, unknown> = {}, options: { urlScheme?: string; clipboard?: string } = {}) => open("./App.tsx", {
  platform, width: 1200, height: 820, locale: "zh-CN", clock: {}, colorScheme: "dark", host: { params: { samples: true, ...params } }, ...options,
});
async function show(app: App) {
  await app.press("label:订阅 >> nth=0");
  await app.clock!.runFor(600);
  await app.waitFor("id:subscriptions-page");
}
const name = (app: App, selector: string) => app.accessibility(selector)?.name ?? "";

export function subscriptionsTests(platform: Platform) {
  const keys = platform === "macos" ? { link: "mod+n", text: "mod+shift+v" } : { link: "ctrl+l", text: "ctrl+shift+v" };

  test("subscriptions: the page opens from the sidebar", async () => {
    const app = await launch(platform);
    await app.press("label:订阅");
    await app.clock!.runFor(600);
    expect(app.count("id:subscriptions-page")).toBe(1);
  });

  test("subscriptions: 添加 is a native menu with every way in, and its items open their dialogs", async () => {
    const app = await launch(platform);
    await show(app);
    await app.press("id:add-menu");
    const labels = (app.menu() ?? []).map(item => item.label);
    expect(labels).toContain("登录服务商…");
    expect(labels).toContain("从链接导入…");
    expect(labels).toContain("导入文件…");
    expect(labels).toContain("导入节点…");
    expect(labels).toContain("添加节点 > Shadowsocks");
    expect(labels).toContain("添加节点 > TrustTunnel");
    await app.chooseMenuItem("导入节点…");
    await app.waitFor("id:nodes-dialog");
    await app.press("role:button[取消]");
    await app.waitFor("id:nodes-dialog", { state: "gone" });
    await app.keyboard.press(keys.link);
    await app.waitFor("id:link-dialog");
    await app.type("id:link-name", "x");
    await app.keyboard.press("escape");
    await app.keyboard.press("escape");
    await app.waitFor("id:link-dialog", { state: "gone" });
    await app.keyboard.press(keys.text);
    await app.waitFor("id:nodes-dialog");
  });

  test("subscriptions: 从链接导入 checks the link, says why it fails, and imports", async () => {
    const app = await launch(platform);
    await show(app);
    await app.keyboard.press(keys.link);
    await app.waitFor("id:link-dialog");
    await app.clear("id:link-url");
    await app.type("id:link-url", "not a link");
    await app.press("id:dialog-submit");
    await app.waitFor("text:请输入有效的订阅链接，以 https:// 开头");
    await app.clear("id:link-url");
    await app.type("id:link-url", "https://sub.example.com/s/403");
    await app.press("id:dialog-submit");
    await app.waitFor("text:无法导入：服务器返回 403，链接可能已过期或被重置");
    await app.clear("id:link-url");
    await app.type("id:link-url", "https://work.example.com/s/9");
    await app.type("id:link-name", "工作");
    await app.press("id:dialog-submit");
    await app.waitFor("id:link-dialog", { state: "gone" });
    await app.waitFor("id:source-external-1");
    expect(name(app, "id:source-external-1")).toContain("工作");
  });

  test("subscriptions: 导入节点 recognises share links and saves them as a subscription", async () => {
    const app = await launch(platform);
    await show(app);
    await app.keyboard.press(keys.text);
    await app.press("id:dialog-submit");
    await app.waitFor("text:粘贴至少一个节点链接，一行一个");
    await app.type("id:nodes-text", "vless://a@hk.example.net:443#%E9%A6%99%E6%B8%AF%2005\ntrojan://b@jp.example.net:443#%E4%B8%9C%E4%BA%AC%2004");
    await app.waitFor("text:已识别 2 个节点");
    await app.press("id:dialog-submit");
    await app.waitFor("id:nodes-dialog", { state: "gone" });
    expect(name(app, "id:source-external-1")).toContain("导入的节点");
  });

  test("subscriptions: 编辑信息… from a row's menu renames it", async () => {
    const app = await launch(platform);
    await show(app);
    await app.rightClick("id:source-main");
    expect((app.menu() ?? []).map(item => item.label)).toContain("编辑信息…");
    await app.chooseMenuItem("编辑信息…");
    await app.waitFor("id:edit-dialog");
    expect(app.value("id:edit-url")).toBe("https://sub.example.com/s/7f3a");
    await app.clear("id:edit-name");
    await app.press("id:dialog-submit");
    await app.waitFor("text:请输入名称");
    await app.type("id:edit-name", "工作订阅");
    await app.press("id:dialog-submit");
    await app.waitFor("id:edit-dialog", { state: "gone" });
    expect(name(app, "id:source-main")).toContain("工作订阅");
  });

  test("subscriptions: the ⋯ menu's checked items switch, and copying the link says so", async () => {
    const app = await launch(platform, {}, { clipboard: "" });
    await show(app);
    await app.press("id:source-nas-more");
    expect((app.menu() ?? []).find(item => item.label === "加入节点池")?.checked).toBe(false);
    await app.chooseMenuItem("加入节点池");
    expect(name(app, "id:source-nas")).not.toContain("不加入节点池");
    await app.press("id:source-main-more");
    expect((app.menu() ?? []).find(item => item.label === "自动更新 · 每 6 小时")?.checked).toBe(true);
    await app.chooseMenuItem("复制订阅链接");
    await app.waitFor("text:已复制订阅链接");
    expect(app.clipboard()).toBe("https://sub.example.com/s/7f3a");
  });

  test("subscriptions: 删除… asks first, and 取消 keeps it", async () => {
    const app = await launch(platform);
    await show(app);
    let answer = "取消";
    app.onDialog(() => answer);
    await app.rightClick("id:source-backup");
    await app.chooseMenuItem("删除…");
    expect(app.dialogs().at(-1)?.title).toBe("删除「备用订阅」？");
    expect(app.count("id:source-backup")).toBe(1);
    answer = "删除";
    await app.rightClick("id:source-backup");
    await app.chooseMenuItem("删除…");
    await app.waitFor("id:source-backup", { state: "gone" });
  });

  test("subscriptions: a click uses a subscription; while combining, clicks switch several on", async () => {
    const app = await launch(platform);
    await show(app);
    expect(name(app, "id:plan-cloud.example-0")).toContain("已启用");
    await app.press("id:source-main");
    expect(name(app, "id:source-main")).toContain("已启用");
    expect(name(app, "id:plan-cloud.example-0")).not.toContain("已启用");
    await app.press("id:combine");
    await app.waitFor("text:点订阅启用或停用，至少保留一个");
    await app.press("id:plan-cloud.example-0");
    expect(name(app, "id:source-main")).toContain("已启用");
    expect(name(app, "id:plan-cloud.example-0")).toContain("已启用");
    await app.press("id:plan-cloud.example-0");
    await app.press("id:source-main");
    expect(name(app, "id:source-main")).toContain("已启用");
  });

  test("subscriptions: a row's chevron lists its nodes, and a node opens its form", async () => {
    const app = await launch(platform);
    await show(app);
    expect(app.count("id:node-source:main-0")).toBe(0);
    await app.press("id:source-main-nodes");
    await app.waitFor("id:node-source:main-0");
    expect(app.accessibility("id:source-main-nodes")?.expanded).toBe(true);
    await app.press("id:node-source:main-0");
    await app.waitFor("id:node-page");
  });

  test("subscriptions: a subscription's node keeps its edits on this device, is marked, and restores the subscription's settings", async () => {
    const app = await launch(platform);
    await show(app);
    await app.press("id:plan-cloud.example-0-nodes");
    const row = "id:node-provider:Example Cloud:0-0";
    await app.press(row);
    await app.waitFor("id:node-page");
    await app.waitUntil(() => app.value("id:node-server") === "hk-01.example.net");
    expect(app.texts().some(text => /^这个节点来自订阅「.+」。修改保存在本机，订阅更新后仍然有效。$/.test(text))).toBe(true);
    expect(app.count("id:node-name >> role:textbox")).toBe(0);
    expect(app.count("id:delete-node")).toBe(0);
    expect(app.count("id:restore-node")).toBe(0);
    expect(app.enabled("id:save-node")).toBe(false);
    await app.press("label:显示密码");
    await app.waitFor("label:隐藏密码");
    await app.clear("id:node-server");
    await app.type("id:node-server", "hk-edit.example.net");
    await app.press("id:save-node");
    await app.waitFor(row);
    expect(name(app, row)).toContain("已修改");
    await app.press(row);
    await app.waitUntil(() => app.value("id:node-server") === "hk-edit.example.net");
    const asked: string[] = [];
    let answer = "取消";
    app.onDialog(dialog => { asked.push(`${dialog.title} ${dialog.message}`); return answer; });
    await app.press("id:restore-node");
    expect(asked[0]).toContain("还原为订阅中的设置？");
    expect(asked[0]).toContain("你在本机做的修改会丢失。");
    expect(app.value("id:node-server")).toBe("hk-edit.example.net");
    answer = "还原";
    await app.press("id:restore-node");
    await app.waitFor("text:已还原为订阅中的设置");
    expect(name(app, row)).not.toContain("已修改");
    await app.press(row);
    await app.waitUntil(() => app.value("id:node-server") === "hk-01.example.net");
    expect(app.count("id:restore-node")).toBe(0);
  });

  test("subscriptions: the node form keeps shared fields when the protocol changes, and checks the port", async () => {
    const app = await launch(platform);
    await show(app);
    await app.press("id:add-menu");
    await app.chooseMenuItem("添加节点 > Shadowsocks");
    await app.waitFor("id:node-page");
    await app.type("id:node-field-password", "example-password");
    await app.press("id:node-protocol");
    await app.press("role:option[Trojan]");
    expect(app.value("id:node-field-password")).toBe("example-password");
    await app.type("id:node-name", "香港 家里");
    await app.type("id:node-server", "hk.example.net");
    await app.clear("id:node-port");
    await app.type("id:node-port", "70000");
    await app.waitFor("text:端口应在 1 到 65535 之间");
    expect(app.enabled("id:save-node")).toBe(false);
    await app.clear("id:node-port");
    await app.type("id:node-port", "443");
    await app.press("id:save-node");
    await app.waitFor("id:source-manual");
  });

  test("subscriptions: a node's IP version is automatic until chosen, and the choice is kept", async () => {
    const app = await launch(platform);
    await show(app);
    await app.press("id:add-menu");
    await app.chooseMenuItem("添加节点 > Trojan");
    await app.waitFor("id:node-field-ip-version >> text:自动");
    await app.type("id:node-name", "家里");
    await app.type("id:node-server", "home.example.net");
    await app.type("id:node-field-password", "example-password");
    await app.press("id:node-field-ip-version");
    await app.press("role:option[IPv4]");
    await app.press("id:save-node");
    await app.press("id:source-manual-nodes");
    await app.press("id:node-source:manual-0");
    await app.waitFor("id:node-field-ip-version >> text:IPv4");
  });

  test("subscriptions: a hand-added node opens for editing, saves its changes and deletes after asking", async () => {
    const app = await launch(platform);
    await show(app);
    await app.press("id:add-menu");
    await app.chooseMenuItem("添加节点 > Trojan");
    await app.type("id:node-name", "家里");
    await app.type("id:node-server", "home.example.net");
    await app.type("id:node-field-password", "example-password");
    await app.press("id:save-node");
    await app.press("id:source-manual-nodes");
    await app.press("id:node-source:manual-0");
    await app.waitFor("id:node-page");
    await app.waitUntil(() => app.value("id:node-server") === "home.example.net");
    expect(app.enabled("id:save-node")).toBe(false);
    await app.clear("id:node-name");
    await app.type("id:node-name", "家里 2");
    await app.press("id:save-node");
    await app.waitFor("id:node-source:manual-0");
    expect(name(app, "id:node-source:manual-0")).toContain("家里 2");
    let answer = "取消";
    app.onDialog(() => answer);
    await app.press("id:node-source:manual-0");
    await app.press("id:delete-node");
    expect(app.dialogs().at(-1)?.title).toBe("删除节点「家里 2」？");
    expect(app.count("id:node-page")).toBe(1);
    answer = "删除";
    await app.press("id:delete-node");
    await app.waitFor("id:source-manual", { state: "gone" });
  });

  test("subscriptions: a second hand-added node with the same name is refused and the form stays", async () => {
    const app = await launch(platform);
    await show(app);
    for (let round = 0; round < 2; round++) {
      await app.press("id:add-menu");
      await app.chooseMenuItem("添加节点 > Trojan");
      await app.type("id:node-name", "家里");
      await app.type("id:node-server", "home.example.net");
      await app.type("id:node-field-password", "example-password");
      await app.press("id:save-node");
    }
    await app.waitFor("text:已有同名节点");
    expect(app.count("id:node-page")).toBe(1);
  });

  test("subscriptions: 添加节点 opens a blank form of that protocol and saves into 手动添加的节点", async () => {
    const app = await launch(platform);
    await show(app);
    await app.press("id:add-menu");
    await app.chooseMenuItem("添加节点 > VLESS");
    await app.waitFor("id:node-page");
    expect(app.enabled("id:save-node")).toBe(false);
    await app.type("id:node-name", "家里");
    await app.type("id:node-server", "home.example.net");
    await app.type("id:node-field-uuid", "6f1c2d3e-8a4b-4c5d-9e6f-1a2b3c4d5e6f");
    await app.press("id:save-node");
    await app.waitFor("id:source-manual");
    expect(name(app, "id:source-manual")).toContain("手动添加的节点");
  });

  test("subscriptions: 编辑覆写 names the line in error and saves once it checks", async () => {
    const app = await launch(platform);
    await show(app);
    await app.press("id:edit-global");
    await app.waitFor("id:override-dialog");
    await app.type("id:override-text", "dns: {}\nproxies [香港 01]");
    await app.waitFor("text:proxies [香港 01]", { timeout: 15000 });
    await app.press("id:dialog-submit");
    await app.waitFor("text:第 2 行：缺少「:」，应写成「键: 值」");
    await app.clear("id:override-text");
    await app.type("id:override-text", "dns: {}\nproxies: []");
    await app.waitFor("text:proxies: []", { timeout: 15000 });
    await app.press("id:dialog-submit");
    await app.waitFor("id:override-dialog", { state: "gone" });
    await app.waitFor("text:两种分流方式都生效 · 已设置");
  });

  test("subscriptions: a provider's page shows its plans, and 退出登录 asks first", async () => {
    const app = await launch(platform);
    await show(app);
    await app.press("id:account-cloud.example");
    await app.waitFor("id:provider-page");
    await app.waitFor("id:provider-plans");
    expect(name(app, "id:provider-plan-2")).toContain("基础版 · 试用");
    app.onDialog(dialog => dialog.title === "退出「Example Cloud」？" ? "退出登录" : null);
    await app.press("id:sign-out");
    await app.waitFor("id:subscriptions-page");
    expect(app.count("id:provider-cloud.example")).toBe(0);
  });

  test("subscriptions: a provider's current plan updates now, and switches its automatic updates and their interval", async () => {
    const app = await launch(platform);
    await show(app);
    await app.press("id:account-cloud.example");
    await app.waitFor("id:provider-updates >> text:2小时前");
    await app.press("id:provider-update");
    await app.waitFor("id:provider-updates >> text:刚刚");
    await app.waitFor("id:provider-interval >> text:每 12 小时");
    await app.press("id:provider-interval");
    await app.press("role:option[每天]");
    await app.waitFor("id:provider-interval >> text:每天");
    await app.press("id:provider-auto");
    await app.waitFor("id:provider-interval", { state: "gone" });
  });

  test("subscriptions: with nothing yet, the empty page signs in to a provider and picks a plan", async () => {
    const app = await launch(platform, { samples: false });
    await show(app);
    await app.waitFor("id:subscriptions-empty");
    await app.press("id:empty-sign-in");
    await app.waitFor("id:sign-in-page");
    await app.type("id:provider-address", "https://north.example.org");
    await app.press("id:provider-verify");
    await app.waitFor("id:sign-in-email");
    await app.type("id:sign-in-email", "user@example.com");
    await app.type("id:sign-in-secret", "wrong");
    await app.press("id:sign-in-submit");
    await app.waitFor("text:邮箱或密码不正确，还可以再试 4 次");
    await app.clear("id:sign-in-secret");
    await app.type("id:sign-in-secret", "example");
    await app.press("id:sign-in-submit");
    await app.waitFor("id:choose-plans");
    await app.press("id:use-plan");
    await app.waitFor("id:provider-north.example.org");
  });

  test("subscriptions: sign-in says how many tries are left, then stops the password after too many", async () => {
    const app = await launch(platform);
    await show(app);
    await app.press("id:add-menu");
    await app.chooseMenuItem("登录服务商…");
    await app.waitFor("id:provider-address");
    await app.type("id:provider-address", "https://panel.example.com");
    await app.press("id:provider-verify");
    await app.waitFor("id:sign-in-email");
    await app.type("id:sign-in-email", "user@example.com");
    for (const left of [4, 3, 2, 1]) {
      await app.clear("id:sign-in-secret");
      await app.type("id:sign-in-secret", "wrong");
      await app.press("id:sign-in-submit");
      await app.waitFor(`text:邮箱或密码不正确，还可以再试 ${left} 次`);
    }
    await app.clear("id:sign-in-secret");
    await app.type("id:sign-in-secret", "wrong");
    await app.press("id:sign-in-submit");
    await app.waitFor("text:尝试次数过多，请稍后再试，或改用邮箱验证码登录");
    expect(app.enabled("id:sign-in-submit")).toBe(false);
    await app.press("label:邮箱验证码");
    await app.press("id:send-code");
    await app.waitFor("text:验证码已发到这个邮箱，10 分钟内有效");
    await app.type("id:sign-in-secret", "000000");
    await app.press("id:sign-in-submit");
    await app.waitFor("text:验证码不正确或已过期");
    await app.clear("id:sign-in-secret");
    await app.type("id:sign-in-secret", "483920");
    await app.press("id:sign-in-submit");
    await app.waitFor("id:provider-panel.example.com");
  });

  test("subscriptions: the home's first-use card opens 从链接导入 empty, and the provider directory", async () => {
    const app = await launch(platform, { samples: false }, { clipboard: "" });
    await app.press("role:button[导入订阅]");
    await app.waitFor("id:link-dialog");
    expect(app.value("id:link-url")).toBe("");
    await app.press("role:button[取消]");
    await app.press("label:首页 >> nth=0");
    await app.press("role:button[登录服务商]");
    await app.waitFor("id:sign-in-page");
    await app.waitFor("id:provider-address");
  });

  test("subscriptions: a link from the URL scheme opens 从链接导入 filled in", async () => {
    const app = await launch(platform, {}, { urlScheme: "mseek://install-config?url=https%3A%2F%2Fsub.example.com%2Fs%2Fqr&name=%E5%B7%A5%E4%BD%9C" });
    await app.waitFor("id:link-dialog");
    expect(app.value("id:link-url")).toBe("https://sub.example.com/s/qr");
    expect(app.value("id:link-name")).toBe("工作");
    await app.waitFor("text:/^已识别：Clash 配置/");
    await app.press("role:button[取消]");
    await app.openWithUrl("mseek://provider?url=https%3A%2F%2Fpanel.example.com");
    await app.waitFor("id:sign-in-page");
    await app.waitFor("id:sign-in-email");
  });
}
