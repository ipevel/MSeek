import { expect, open, test, type App, type Platform } from "nsh/test";

export const launch = (platform: Platform, params: Record<string, unknown> = {}) => open("./App.tsx", {
  platform, width: 1200, height: 820, locale: "zh-CN", clock: {}, colorScheme: "dark", host: { params: { samples: true, ...params } },
});

async function rules(platform: Platform, params: Record<string, unknown> = {}) {
  const app = await launch(platform, params);
  await app.press("label:规则");
  await app.clock!.runFor(600);
  return app;
}

const label = (app: App, selector: string) => app.accessibility(selector)?.label ?? "";
async function choose(app: App, menu: string, item: string) {
  await app.press(menu);
  await app.chooseMenuItem(item);
  await app.clock!.runFor(300);
}

export function rulesTests(platform: Platform) {
  test("rules: the page opens from the sidebar", async () => {
    const app = await rules(platform);
    expect(app.count("id:rules-page")).toBe(1);
    expect(label(app, "id:plan-default")).toContain("当前");
    expect(label(app, "id:plan-main-rules")).toContain("Clash 配置");
    expect(label(app, "id:plan-main-rules")).toContain("订阅");
    expect(app.texts().some(text => text.startsWith("更新:"))).toBe(true);
  });

  test("rules: choosing a plan routes with it; a subscription's plan is read only, and copied to be changed (D189)", async () => {
    const app = await rules(platform);
    await app.press("id:plan-main-rules");
    await app.clock!.runFor(300);
    expect(app.count("text:DOMAIN-SUFFIX,openai.com")).toBe(1);
    expect(app.texts()).toContain("来自订阅「Clash 配置」，随订阅更新。要修改，请复制一份。");
    expect(app.count("id:rules-add")).toBe(0);
    expect(label(app, "id:plan-default")).toContain("当前");
    await app.press("id:plan-use");
    await app.clock!.runFor(300);
    expect(label(app, "id:plan-main-rules")).toContain("当前");
    expect(app.count("id:plan-use")).toBe(0);
    await choose(app, "id:plan-menu", "复制方案…");
    await app.waitFor("id:plan-dialog");
    expect(app.value("id:plan-name")).toBe("Clash 配置 副本");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(400);
    expect(label(app, "id:plan-plan-1")).toContain("当前");
    expect(label(app, "id:plan-plan-1")).not.toContain("订阅");
    expect(app.count("id:rules-add")).toBe(1);
    await app.rightClick("id:plan-default");
    await app.chooseMenuItem("使用「默认」");
    await app.clock!.runFor(300);
    expect(label(app, "id:plan-default")).toContain("当前");
    expect(app.count("id:rules-add")).toBe(1);
  });

  test("rules: adding, editing and deleting a rule (with undo)", async () => {
    const app = await rules(platform);
    await app.press("id:rules-add");
    await app.waitFor("id:rule-dialog");
    await app.press("id:rule-kind");
    await app.press("域名后缀");
    await app.type("id:rule-value", "bad value");
    await app.press("id:dialog-submit");
    await app.waitFor("text:不能含有逗号或空格");
    await app.clear("id:rule-value");
    await app.type("id:rule-value", "example.org");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(400);
    expect(label(app, "id:rule-71")).toBe("example.org，节点选择");
    expect(label(app, "id:rule-72")).toContain("其他流量");
    await app.press("id:rule-71");
    await app.waitFor("text:编辑规则");
    await app.press("id:rule-policy");
    await app.press("直连");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(400);
    expect(label(app, "id:rule-71")).toBe("example.org，直连");
    await choose(app, "id:rule-menu-71", "删除");
    expect(label(app, "id:rule-71")).toContain("其他流量");
    await app.waitFor("text:已删除规则「example.org」");
    await app.press("label:撤销");
    await app.clock!.runFor(300);
    expect(label(app, "id:rule-71")).toBe("example.org，直连");
    expect(app.count("id:rule-menu-72")).toBe(0);
    expect(app.count("id:match-policy")).toBe(1);
  });

  test("rules: moving a rule from its menu and by dragging; MATCH stays last", async () => {
    const app = await rules(platform);
    expect(label(app, "id:rule-0")).toBe("目标端口 22，直连");
    await choose(app, "id:rule-menu-1", "上移");
    expect(label(app, "id:rule-0")).toBe("广告，广告拦截");
    await choose(app, "id:rule-menu-4", "移到最前");
    expect(label(app, "id:rule-0")).toBe("Netflix，Netflix");
    await choose(app, "id:rule-menu-0", "下移");
    expect(label(app, "id:rule-1")).toBe("Netflix，Netflix");
    const row = app.layout("id:rule-0")!;
    await app.drag("label:拖动以调整顺序：广告", { y: row.height * 2 });
    await app.clock!.runFor(300);
    expect(label(app, "id:rule-2")).toBe("广告，广告拦截");
    await app.press("id:rule-menu-70");
    expect(app.menu()?.find(item => item.label === "下移")?.disabled).toBe(true);
    await app.closeMenu();
    expect(label(app, "id:rule-71")).toContain("其他流量");
  });

  test("rules: the tester says which rule a website or an address meets", async () => {
    const app = await rules(platform);
    await app.type("id:rule-tester", "https://api.openai.com/v1");
    await app.waitFor("text:api.openai.com 匹配第 50 条「AI 服务」→ AI 服务");
    expect(app.accessibility("id:rule-49")?.selected).toBe(true);
    await app.clear("id:rule-tester");
    await app.type("id:rule-tester", "192.168.1.10");
    await app.waitFor("text:192.168.1.10 匹配第 70 条「局域网」→ 直连");
    await app.clear("id:rule-tester");
    await app.type("id:rule-tester", "example.com:22");
    await app.waitFor("text:example.com 匹配第 1 条「目标端口 22」→ 直连");
    await app.clear("id:rule-tester");
    await app.type("id:rule-tester", "not a host");
    await app.waitFor("text:输入域名或 IP 地址，比如 api.openai.com 或 192.168.1.10");
    await app.clear("id:rule-tester");
    await app.type("id:rule-search", "youtube");
    await app.clock!.runFor(200);
    expect(app.count("label:YouTube，YouTube")).toBe(1);
    expect(app.count("label:Netflix，Netflix")).toBe(0);
    expect(app.texts()).toContain("筛选时不能拖动排序。");
    await app.type("id:rule-search", "zzz");
    await app.waitFor("id:rules-empty");
    await app.press("label:清除筛选");
    await app.clock!.runFor(200);
    expect(app.count("label:Netflix，Netflix")).toBe(1);
  });

  test("rules: adding a group; a group in use can't be deleted", async () => {
    const app = await rules(platform);
    await app.press("label:策略组 27");
    await app.clock!.runFor(300);
    await app.press("id:rules-add");
    await app.waitFor("id:group-dialog");
    await app.press("id:dialog-submit");
    await app.waitFor("text:请填写名称");
    await app.type("id:group-name", "节点选择");
    await app.waitFor("text:已有同名的策略组");
    await app.clear("id:group-name");
    await app.type("id:group-name", "游戏");
    await app.press("id:group-kind");
    await app.press("自动测速");
    await app.waitFor("id:group-url");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(400);
    expect(app.count("id:group-游戏")).toBe(1);
    expect(label(app, "id:group-游戏")).toContain("自动测速");
    await app.press("id:group-menu-🚀 Proxy");
    const remove = app.menu()?.find(item => item.label.startsWith("删除"));
    expect(remove?.disabled).toBe(true);
    expect(remove?.label).toMatch(/^删除（\d+ 处在用）$/);
    await app.closeMenu();
    await app.press("id:group-🚀 Proxy");
    await app.waitFor("id:group-dialog");
    expect(app.enabled("id:delete-group")).toBe(false);
    expect(app.texts().some(text => text.includes("先改掉它们才能删除"))).toBe(true);
    await app.press("label:取消");
    await app.clock!.runFor(300);
    await choose(app, "id:group-menu-游戏", "删除");
    expect(app.count("id:group-游戏")).toBe(0);
    await app.waitFor("text:已删除策略组「游戏」");
    await app.press("label:撤销");
    await app.clock!.runFor(300);
    expect(app.count("id:group-游戏")).toBe(1);
  });

  test("rules: new, rename and delete a plan; deleting asks first", async () => {
    const app = await rules(platform);
    await app.press("id:plan-new");
    await app.waitFor("id:plan-dialog");
    await app.type("id:plan-name", "默认");
    await app.press("id:dialog-submit");
    await app.waitFor("text:已有同名的方案");
    await app.clear("id:plan-name");
    await app.type("id:plan-name", "出差");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(400);
    expect(label(app, "id:plan-plan-1")).toContain("当前");
    await choose(app, "id:plan-menu", "重命名…");
    await app.waitFor("id:plan-dialog");
    await app.clear("id:plan-name");
    await app.type("id:plan-name", "旅行");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(400);
    expect(label(app, "id:plan-plan-1")).toContain("旅行");
    const asked: string[] = [];
    let answer = "取消";
    app.onDialog(dialog => { asked.push(`${dialog.title} ${dialog.message}`); return answer; });
    await choose(app, "id:plan-menu", "删除方案…");
    expect(asked[0]).toContain("删除「旅行」？");
    expect(asked[0]).toContain("这是正在使用的方案");
    expect(app.count("id:plan-plan-1")).toBe(1);
    answer = "删除";
    await choose(app, "id:plan-menu", "删除方案…");
    expect(app.count("id:plan-plan-1")).toBe(0);
    expect(label(app, "id:plan-default")).toContain("当前");
    await choose(app, "id:rule-menu-0", "删除");
    answer = "恢复默认";
    await choose(app, "id:plan-menu", "恢复默认…");
    expect(asked.some(text => text.includes("恢复默认方案？"))).toBe(true);
    expect(label(app, "id:rule-0")).toBe("目标端口 22，直连");
  });

  test("rules: a new plan starts from the chosen source and is named after it until a name is typed", async () => {
    const app = await rules(platform);
    await app.press("id:plan-new");
    await app.waitFor("id:plan-dialog");
    expect(app.value("id:plan-name")).toBe("");
    await app.press("id:plan-from");
    await app.press("role:option[Clash 配置（订阅）]");
    expect(app.value("id:plan-name")).toBe("Clash 配置 副本");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(400);
    expect(label(app, "id:plan-plan-1")).toContain("当前");
    expect(label(app, "id:rule-0")).toBe("openai.com，AI 服务");
    await app.press("id:plan-new");
    await app.waitFor("id:plan-dialog");
    await app.type("id:plan-name", "从零开始");
    await app.press("id:plan-from");
    await app.press("role:option[空白方案]");
    expect(app.value("id:plan-name")).toBe("从零开始");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(400);
    expect(label(app, "id:plan-plan-2")).toContain("当前");
    expect(app.count("id:rule-0")).toBe(1);
    expect(app.count("id:rule-1")).toBe(0);
  });

  test("rules: checking for a template update says how it went under the list", async () => {
    const app = await rules(platform);
    expect(app.texts()).toContain("默认方案基于内置分流模板。");
    await app.press("id:template-check");
    await app.waitFor("text:正在检查分流模板的更新…");
    expect(app.accessibility("id:template-check")?.disabled).toBe(true);
    await app.clock!.runFor(1200);
    await app.waitFor("text:分流模板已是最新。");
  });

  test("rules: the rule route opens the new-rule form filled in, the rule going first", async () => {
    const app = await open("../shared/desktop/rules/routeHarness.tsx", { platform, width: 1200, height: 820, locale: "zh-CN", clock: {}, host: { params: { samples: true } } });
    await app.press("id:route-domain");
    await app.waitFor("id:rule-dialog");
    expect(app.value("id:rule-value")).toBe("example.org");
    expect(app.texts()).toContain("加入「默认」，放在最前面。");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(400);
    expect(label(app, "id:rule-0")).toBe("example.org，节点选择");
    await app.press("id:route-ip");
    await app.waitFor("id:rule-dialog");
    expect(app.value("id:rule-value")).toBe("203.0.113.7/32");
    await app.press("label:取消");
    await app.clock!.runFor(400);
    expect(label(app, "id:rule-0")).toBe("example.org，节点选择");
  });

  test("rules: with no subscription the default plan still works", async () => {
    const app = await rules(platform, { samples: false });
    expect(app.count("id:plan-main-rules")).toBe(0);
    expect(app.texts()).toContain("还没有订阅：方案照样可以编辑，导入订阅后按选中的方案分流。");
    await app.press("id:rules-add");
    await app.waitFor("id:rule-dialog");
    await app.press("id:rule-kind");
    await app.press("完整域名");
    await app.type("id:rule-value", "intranet.example");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(400);
    expect(label(app, "id:rule-71")).toBe("intranet.example，节点选择");
  });

  test("rules: networks and chained exits", async () => {
    const app = await rules(platform);
    await app.press("label:策略组 27");
    await app.clock!.runFor(300);
    expect(app.count("id:network-家里")).toBe(1);
    await app.press("id:add-network");
    await app.waitFor("id:network-dialog");
    await app.press("id:dialog-submit");
    await app.waitFor("text:请填写授权密钥");
    await app.type("id:network-name", "实验室");
    await app.type("id:network-key", "tskey-auth-abc123");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(300);
    expect(label(app, "id:network-实验室")).toContain("正在连接");
    await app.clock!.runFor(1500);
    expect(label(app, "id:network-实验室")).toContain("在线");
    await app.press("label:规则 72");
    await app.press("id:rules-add");
    await app.press("id:rule-policy");
    await app.press("实验室");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(400);
    expect(label(app, "id:rule-71")).toBe("广告，实验室");
    await app.press("label:策略组 27");
    app.onDialog(dialog => dialog.title?.includes("实验室") ? "删除" : null);
    await app.rightClick("id:network-实验室");
    await app.chooseMenuItem("删除…");
    await app.clock!.runFor(300);
    expect(app.count("id:network-实验室")).toBe(0);
    await app.press("id:exit-gate");
    await app.waitFor("id:gate-dialog");
    await app.press("id:gate-enabled");
    await app.press("label:日本");
    await app.press("label:韩国");
    await app.press("id:dialog-submit");
    await app.waitFor("text:至少选一个国家");
    await app.press("label:美国");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(400);
    expect(label(app, "id:exit-gate")).toContain("已就绪");
  });

  test("rules: a Tailscale network keeps D68's options, turns off and resets its identity from its menu (D105)", async () => {
    const app = await rules(platform);
    await app.press("label:策略组 27");
    await app.clock!.runFor(300);
    await app.rightClick("id:network-家里");
    await app.chooseMenuItem("编辑…");
    await app.waitFor("id:network-dialog");
    await app.type("id:network-exit", "nas");
    await app.press("id:network-derp");
    await app.press("id:dialog-submit");
    await app.clock!.runFor(1500);
    expect(label(app, "id:network-家里")).toContain("在线");
    await app.rightClick("id:network-家里");
    await app.chooseMenuItem("停用");
    await app.clock!.runFor(300);
    expect(label(app, "id:network-家里")).toContain("已停用");
    await app.rightClick("id:network-家里");
    await app.chooseMenuItem("启用");
    await app.clock!.runFor(1500);
    expect(label(app, "id:network-家里")).toContain("在线");
    app.onDialog(dialog => dialog.title?.includes("Tailscale") ? "重置" : null);
    await app.rightClick("id:network-家里");
    await app.chooseMenuItem("重置 Tailscale 标识…");
    await app.clock!.runFor(300);
    expect(label(app, "id:network-家里")).toContain("已停用");
    await app.rightClick("id:network-家里");
    await app.chooseMenuItem("编辑…");
    await app.waitFor("id:network-dialog");
    expect(app.value("id:network-exit")).toBe("nas");
    expect(app.value("id:network-key")).toBe("");
    expect(app.accessibility("id:network-derp")?.checked).toBe("true");
  });
}
