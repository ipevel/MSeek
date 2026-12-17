import { expect, open, test, type App } from "nsh/test";

export function networkTests(platform: "ios" | "android") {
  const ios = platform === "ios";
  const switches = !ios;
  const unsupported = "此平台不支持";
  const launch = (options: { locale?: string; tab?: number; samples?: boolean } = {}) => open("./App.tsx", { platform,
    width: platform === "ios" ? 390 : 412, height: 844, safeArea: { top: platform === "ios" ? 54 : 24, bottom: platform === "ios" ? 34 : 24, left: 0, right: 0 },
    locale: options.locale ?? "zh-CN", clock: {}, colorScheme: "light",
    host: { params: options.samples === false ? { tab: options.tab ?? 5 } : { samples: true, tab: options.tab ?? 5 } } });
  const settle = (app: App, ms = 500) => app.clock!.runFor(ms);
  async function entry(title: string, options?: Parameters<typeof launch>[0]) {
    const app = await launch(options);
    await settle(app, 300);
    await app.press(`label:${title}`);
    await settle(app);
    return app;
  }
  async function choose(app: App, row: string, option: string) {
    await app.press(`label:${row}`);
    await settle(app);
    await app.press(`label:${option}`);
    await settle(app);
  }

  test("组网 and 链式出口 are 设置's entries; 组网 lists the networks with their status", async () => {
    const app = await launch();
    await settle(app, 300);
    for (const text of ["组网", "链式出口", "1 个在线", "WARP"]) expect(app.texts()).toContain(text);
    expect(app.texts()).not.toContain("Tailscale");
    await app.press("label:组网");
    await settle(app);
    expect(app.shows("label:家里，在线")).toBe(true);
    expect(app.texts()).toContain("Tailscale · 100.101.12.4 · 4 台设备");
    if (ios) {
      expect(app.enabled("label:办公室，此平台不支持")).toBe(false);
      expect(app.texts()).toContain(`ZeroTier · ${unsupported}`);
    } else {
      expect(app.shows("label:办公室，等待授权")).toBe(true);
      expect(app.texts()).toContain("ZeroTier · 本机 ID a1c93e70b2 · 经由 节点选择");
    }
    expect(app.texts()).toContain("添加网络");
  });

  test("a Tailscale network: the form checks itself, keeps D68's options, joins with a key and comes online", async () => {
    const app = await entry("组网");
    await app.press("id:add-network");
    await settle(app);
    for (const text of ["Tailscale", "ZeroTier", "EasyTier", "登录方式", "认证密钥", "控制服务器 URL", "经由", "低电量模式", "出口节点", "始终使用 DERP", "使用 Tailscale 子网"])
      expect(app.texts()).toContain(text);
    expect(app.texts()).not.toContain("重置 Tailscale 标识");
    expect(app.texts()).not.toContain("删除网络");
    for (const kind of ["ZeroTier", "EasyTier"]) expect(app.enabled(`label:${kind}`)).toBe(!ios);
    expect(app.texts().includes(unsupported)).toBe(ios);
    await app.press("id:network-save");
    expect(app.texts()).toContain("请填写名称");
    await app.type("label:名称", "家里");
    await app.press("id:network-save");
    expect(app.texts()).toContain("已有同名的网络");
    await app.clear("label:名称");
    await app.type("label:名称", "实验室");
    await app.press("id:network-save");
    expect(app.texts()).toContain("请填写认证密钥");
    await app.type("label:认证密钥", "tskey-auth-abc123");
    await app.type("label:控制服务器 URL", "http://hs.example");
    await app.press("id:network-save");
    expect(app.texts()).toContain("填写 https:// 开头的地址");
    await app.clear("label:控制服务器 URL");
    await app.type("label:控制服务器 URL", "https://hs.example");
    await choose(app, "登录方式", "浏览器登录");
    expect(app.count("label:认证密钥")).toBe(0);
    expect(app.texts()).toContain("保存后在浏览器里登录 Tailscale，登录后连上。");
    await choose(app, "登录方式", "认证密钥");
    expect(app.value("label:认证密钥")).toBe("tskey-auth-abc123");
    await choose(app, "经由", "节点选择");
    await app.type("label:出口节点", "nas");
    if (switches) for (const option of ["低电量模式", "始终使用 DERP", "使用 Tailscale 子网"]) await app.press(`label:${option}`);
    await app.press("id:network-save");
    await settle(app);
    expect(app.shows("label:实验室，正在连接")).toBe(true);
    await settle(app, 1500);
    expect(app.shows("label:实验室，在线")).toBe(true);
    expect(app.texts().some(text => text.startsWith("Tailscale · 100.") && text.endsWith("· 1 台设备 · 经由 节点选择"))).toBe(true);
    await app.press("id:network-实验室");
    await settle(app);
    for (const text of ["在线", "地址", "设备", "1 台", "重置 Tailscale 标识", "删除网络"]) expect(app.texts()).toContain(text);
    expect(app.value("label:出口节点")).toBe("nas");
    expect(app.value("label:控制服务器 URL")).toBe("https://hs.example");
    if (switches) {
      expect(app.accessibility("label:低电量模式")?.checked).toBe("false");
      expect(app.accessibility("label:始终使用 DERP")?.checked).toBe("true");
      expect(app.accessibility("label:使用 Tailscale 子网")?.checked).toBe("false");
    }
  });

  test("a browser sign-in waits, then signs in; off keeps the network; resetting the identity and deleting ask first", async () => {
    const app = await entry("组网");
    await app.press("id:add-network");
    await settle(app);
    await app.type("label:名称", "笔记本");
    await choose(app, "登录方式", "浏览器登录");
    await app.press("id:network-save");
    await settle(app, 1500);
    expect(app.shows("label:笔记本，等待登录")).toBe(true);
    await app.press("id:network-笔记本");
    await settle(app);
    expect(app.texts()).toContain("在浏览器里登录 Tailscale 后连上。");
    await app.press("id:network-sign-in");
    await settle(app, 1500);
    expect(app.texts()).toContain("在线");
    expect(app.texts()).toContain("启用");
    if (switches) {
      await app.press("label:启用");
      await settle(app);
      expect(app.texts()).toContain("已停用");
      expect(app.texts()).toContain("停用时离开这个网络，设置与登录都保留。");
      await app.press("label:启用");
      expect(app.texts()).toContain("正在连接");
      await settle(app, 1500);
      expect(app.texts()).toContain("等待登录");
    }
    await app.press("label:重置 Tailscale 标识");
    await settle(app, 300);
    expect(app.texts()).toContain("重置 Tailscale 标识？");
    await app.press("label:取消");
    await settle(app, 300);
    expect(app.texts()).toContain(switches ? "等待登录" : "在线");
    await app.press("label:重置 Tailscale 标识");
    await settle(app, 300);
    await app.press("label:重置");
    await settle(app, 300);
    expect(app.texts()).toContain("已停用");
    await app.press("label:删除网络");
    await settle(app, 300);
    expect(app.texts()).toContain("删除「笔记本」？");
    await app.press("label:删除");
    await settle(app);
    expect(app.count("id:network-笔记本")).toBe(0);
    expect(app.shows("label:家里，在线")).toBe(true);
  });

  if (ios) test("iOS lists ZeroTier and EasyTier greyed; a network it can't join still deletes after asking", async () => {
    const app = await entry("组网");
    await app.press("id:add-network");
    await settle(app);
    expect(app.texts().filter(text => text === unsupported).length).toBe(2);
    await expect(app.press("label:ZeroTier")).rejects.toMatchObject({ code: "ERR_NSH_TEST_DISABLED" });
    expect(app.accessibility("label:Tailscale")?.selected).toBe(true);
    await app.back();
    await settle(app);
    await app.drag("id:network-办公室", { x: -340 });
    await settle(app, 600);
    expect(app.texts()).toContain("删除「办公室」？");
    await app.press("label:删除");
    await settle(app, 300);
    expect(app.count("id:network-办公室")).toBe(0);
  });

  if (!ios) test("ZeroTier waits for approval with this device's node ID; EasyTier needs its peers; a row swiped left deletes after asking", async () => {
    const app = await entry("组网");
    await app.press("id:add-network");
    await settle(app);
    await app.press("label:ZeroTier");
    await settle(app, 300);
    expect(app.texts()).toContain("网络 ID");
    expect(app.texts()).not.toContain("低电量模式");
    await app.type("label:名称", "实验室网");
    await app.type("label:网络 ID", "123");
    await app.press("id:network-save");
    expect(app.texts()).toContain("填写 16 位的网络 ID（0–9、a–f）");
    await app.clear("label:网络 ID");
    await app.type("label:网络 ID", "8F2A91C3D04E5B17");
    await app.press("id:network-save");
    await settle(app, 1700);
    expect(app.shows("label:实验室网，等待授权")).toBe(true);
    await app.press("id:network-实验室网");
    await settle(app);
    expect(app.texts()).toContain("在 ZeroTier 的管理页里授权这台设备后连上。点按节点 ID 可以复制。");
    expect(app.value("label:网络 ID")).toBe("8f2a91c3d04e5b17");
    await app.press("id:network-node-id");
    expect(app.texts().some(text => text.includes("已复制本机节点 ID。"))).toBe(true);
    await app.back();
    await settle(app);
    await app.press("id:add-network");
    await settle(app);
    await app.press("label:EasyTier");
    await settle(app, 300);
    await app.type("label:名称", "机房");
    await app.type("label:网络名称", "lab");
    await app.press("id:network-save");
    expect(app.texts()).toContain("请填写网络密钥");
    await app.type("label:网络密钥", "s3cret");
    await app.press("id:network-save");
    expect(app.texts()).toContain("至少填写一个节点地址，例如 tcp://public.example.com:11010");
    await app.type("label:节点地址", "tcp://public.example.com:11010");
    await app.press("id:network-save");
    await settle(app, 1700);
    expect(app.shows("label:机房，在线")).toBe(true);
    expect(app.texts()).toContain("EasyTier · 10.144.0.3");
    await app.drag("id:network-机房", { x: -340 });
    await settle(app, 600);
    expect(app.texts()).toContain("删除「机房」？");
    await app.press("label:取消");
    await settle(app, 300);
    expect(app.count("id:network-机房")).toBe(1);
    await app.drag("id:network-机房", { x: -340 });
    await settle(app, 600);
    await app.press("label:删除");
    await settle(app, 300);
    expect(app.count("id:network-机房")).toBe(0);
  });

  test("链式出口: WARP's group, protocol and account; turning it off shows on the list", async () => {
    const app = await entry("链式出口");
    expect(app.shows("label:WARP 出口，已就绪")).toBe(true);
    if (ios) expect(app.enabled(`label:VPN Gate 出口，${unsupported}`)).toBe(false);
    else expect(app.shows("label:VPN Gate 出口，未启用")).toBe(true);
    expect(app.texts()).toContain("经由 节点选择 · MASQUE（HTTP/2）");
    await app.press("id:exit-warp");
    await settle(app);
    for (const text of ["已注册", "12 月 3 日注册 · 设备 4f2c91", "只需要 TCP，任何节点都能当跳板"]) expect(app.texts()).toContain(text);
    await choose(app, "协议", "WireGuard");
    expect(app.texts()).toContain("需要节点转发 UDP");
    await choose(app, "经由", "国际流媒体");
    expect(app.texts()).toContain("国际流媒体");
    if (switches) await app.press("label:启用");
    await app.back();
    await settle(app);
    expect(app.shows(`label:WARP 出口，${switches ? "未启用" : "已就绪"}`)).toBe(true);
    expect(app.texts()).toContain("经由 国际流媒体 · WireGuard");
  });

  test("with nothing yet, 组网 offers 添加网络 and WARP registers once it is turned on", async () => {
    const app = await launch({ samples: false });
    await settle(app, 300);
    expect(app.texts()).toContain("无");
    expect(app.texts()).toContain("关闭");
    await app.press("label:组网");
    await settle(app);
    expect(app.texts()).toContain("用来访问自己的设备，只作规则的目标，不当代理出口。");
    expect(app.count("label:添加网络")).toBe(1);
    await app.back();
    await settle(app);
    await app.press("label:链式出口");
    await settle(app);
    await app.press("id:exit-warp");
    await settle(app);
    expect(app.texts()).toContain("未注册");
    expect(app.texts()).toContain("启用后自动注册一个免费账户。");
    if (switches) {
      await app.press("label:启用");
      expect(app.texts()).toContain("已注册");
    }
  });

  if (!ios) test("VPN Gate: the warning, its settings, the countries (one at least) and the servers in use", async () => {
    const app = await entry("链式出口");
    await app.press("id:exit-gate");
    await settle(app);
    for (const text of ["换一个 IP，不保护隐私", "服务器 · 在用 3 台", "vpn-jp-118", "vpn-jp-204", "vpn-jp-311"]) expect(app.texts()).toContain(text);
    await app.press("label:启用");
    await choose(app, "服务器数量", "2 台");
    expect(app.texts()).toContain("服务器 · 在用 2 台");
    await choose(app, "分配方式", "按连接轮换");
    expect(app.texts()).toContain("每个连接换一台，网站看到的 IP 会变");
    await choose(app, "经由", "节点选择");
    await app.press("label:韩国");
    expect(app.accessibility("label:韩国")?.selected).toBe(false);
    await app.press("label:日本");
    expect(app.texts()).toContain("至少选一个国家。");
    expect(app.accessibility("label:日本")?.selected).toBe(true);
    await app.press("label:美国");
    expect(app.accessibility("label:美国")?.selected).toBe(true);
    await app.press("id:gate-refresh");
    expect(app.texts()).toContain("正在刷新…");
    await settle(app, 1000);
    expect(app.texts()).toContain("立即刷新");
    expect(app.texts()).toContain("vpn-jp-118");
    expect(app.texts()).not.toContain("vpn-kr-031");
    await app.back();
    await settle(app);
    expect(app.shows("label:VPN Gate 出口，已就绪")).toBe(true);
    expect(app.texts()).toContain("经由 节点选择 · 日本、美国");
  });

  test("a rule can send traffic to a network or a chained exit that is on (D105, as D124)", async () => {
    const app = await launch({ tab: 1 });
    await settle(app, 300);
    await app.press("label:默认 编辑");
    await settle(app);
    await app.press("label:新建规则");
    await settle(app);
    await app.press("label:策略");
    await settle(app);
    for (const option of ["家里", "WARP 出口"]) expect(app.count(`label:${option}`)).toBe(1);
    expect(app.count("label:办公室")).toBe(ios ? 0 : 1);
    expect(app.count("label:VPN Gate 出口")).toBe(0);
    await app.press("label:家里");
    await settle(app);
    expect(app.texts()).toContain("家里");
    expect(app.count("label:恢复默认")).toBe(0);
    await app.press("label:完成");
    await settle(app);
    expect(app.texts()).toContain("恢复默认");
  });

  test("the node form lists every protocol; on iOS what its kernel lacks is greyed (D105)", async () => {
    const app = await launch({ tab: 4 });
    await settle(app, 300);
    await app.press("label:添加");
    await settle(app);
    for (const protocol of ["Sudoku", "OpenVPN", "ZeroTier", "EasyTier"]) expect(app.enabled(`label:${protocol}`)).toBe(!ios);
    expect(app.enabled("label:Shadowsocks")).toBe(true);
    await app.press("label:Shadowsocks");
    await settle(app);
    await app.press("label:协议");
    await settle(app);
    for (const protocol of ["Sudoku", "OpenVPN", "ZeroTier", "EasyTier"]) expect(app.enabled(`label:${protocol}`)).toBe(!ios);
    expect(app.texts().filter(text => text === unsupported).length).toBe(ios ? 4 : 0);
    await app.back();
    await settle(app);
    await app.press("label:插件");
    await settle(app);
    expect(app.enabled("label:restls")).toBe(!ios);
    expect(app.enabled("label:shadow-tls")).toBe(true);
    await app.press("label:shadow-tls");
    await settle(app);
    expect(app.texts()).toContain("shadow-tls");
  });

  test("组网 and 链式出口 follow the language: English on an English device", async () => {
    const app = await launch({ locale: "en-US" });
    await settle(app, 300);
    for (const text of ["Networks", "Chained Exits", "1 Online"]) expect(app.texts()).toContain(text);
    await app.press("label:Networks");
    await settle(app);
    expect(app.shows("label:家里，Online")).toBe(true);
    expect(app.texts()).toContain("Add Network");
    expect(app.texts()).not.toContain("添加网络");
  });
}
