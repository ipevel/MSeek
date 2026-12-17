import { expect, open, test, type Platform } from "nsh/test";
import { cities } from "./fixtures/home";
import { homeStrings } from "./zh";

const zh = homeStrings.zh;

export function homeTests(platform: Platform) {
  const launch = () => open("./App.tsx", { width: platform === "android" ? 412 : 1360, height: 860, platform, locale: "zh-CN", clock: {}, colorScheme: "dark", host: { params: { samples: true } } });
  test("mode and speed testing are available whether or not connected (D25)", async () => {
    const app = await launch();
    async function checkControls() {
      for (const mode of Object.values(zh.modes)) {
        expect(app.accessibility(`label:${mode}`)?.disabled).toBe(false);
      }
      if (platform === "android") {
        await app.press(`label:${zh.nodes}`);
        await app.clock!.runFor(500);
      }
      expect(app.accessibility("id:test-all")?.disabled).toBe(false);
      if (platform === "android") {
        await app.press(`label:${zh.back}`);
        await app.clock!.runFor(500);
      }
    }
    await checkControls();
    await app.press("id:connect");
    await app.clock!.runFor(1000);
    await checkControls();
    await app.press("id:connect");
    await app.clock!.runFor(600);
    await checkControls();
  });
  test("home renders and connects, cancels and disconnects", async () => {
    const app = await launch();
    expect(app.texts()).toContain(zh.title.off);
    await app.press("id:connect");
    expect(app.texts()).toContain(zh.title.connecting);
    await app.press("id:connect");
    await app.clock!.runFor(1000);
    expect(app.texts()).toContain(zh.title.off);
    await app.press("id:connect");
    await app.clock!.runFor(1000);
    expect(app.layout("id:connect")?.clipped).toBe(false);
    expect(app.accessibility("id:connect")?.label).toBe(`${zh.title.on}，${zh.action.on}`);
    expect(app.texts()).toContain(zh.title.on);
    await app.press("id:connect");
    expect(app.texts()).toContain(zh.title.disconnecting);
    await app.clock!.runFor(600);
    expect(app.texts()).toContain(zh.title.off);
  });
  test("switches modes without dropping the connection", async () => {
    const app = await launch();
    await app.setColorScheme("light");
    await app.press("id:connect");
    await app.clock!.runFor(1000);
    await app.press(`label:${zh.modes.global}`);
    expect(app.accessibility(`label:${zh.modes.global}`)?.checked).toBe("true");
    expect(app.texts()).toContain(zh.title.on);
    await app.press(`label:${zh.modes.direct}`);
    expect(app.texts()).toContain(zh.direct);
    await app.press(`label:${zh.modes.smart}`);
    expect(app.texts()).toContain(zh.title.on);
  });
  test("filters nodes, retries a timeout and recovers on a different exit", async () => {
    const app = await launch();
    await app.press("id:connect");
    await app.clock!.runFor(1000);
    await app.press(`label:${zh.modes.global}`);
    if (platform === "android") {
      await app.press(`label:${zh.change}`);
      await app.clock!.runFor(500);
    }
    await app.type(`label:${zh.search}`, cities[3]);
    await app.press(`text:${cities[3]} 01`);
    await app.clock!.runFor(1000);
    expect(app.texts()).toContain(zh.title.failed);
    await app.press("id:connect");
    await app.clock!.runFor(1000);
    expect(app.texts()).toContain(zh.title.failed);
    await app.press(`label:改用「${cities[0]} 01」`);
    await app.clock!.runFor(1000);
    expect(app.texts()).toContain(zh.title.on);
  });
  if (platform === "android") return;
  test("with no subscription the home is the way in: sign in or import (D122)", async () => {
    const app = await open("./App.tsx", { width: 1360, height: 860, platform, locale: "zh-CN", clock: {}, host: { params: {} } });
    expect(app.count("id:first-use")).toBe(1);
    expect(app.texts()).not.toContain(zh.noProfileTitle);
    await app.press("id:sign-in");
    await app.clock!.runFor(600);
    expect(app.count("id:first-use")).toBe(0);
    expect(app.texts()).toContain("登录服务商");
  });
  test("the first connection waits for the system's permission, then connects (D122)", async () => {
    const app = await open("./App.tsx", { width: 1360, height: 860, platform, locale: "zh-CN", clock: {}, host: { params: { samples: true, authorize: true } } });
    await app.press("id:connect");
    await app.clock!.runFor(300);
    expect(app.texts()).toContain("等待授权");
    if (platform === "macos") {
      expect(app.count("id:extension-guide")).toBe(1);
      await app.press("id:dialog-submit");
    }
    else {
      expect(app.accessibility("id:connect")?.disabled).toBe(true);
      await app.press("label:取消");
      await app.clock!.runFor(300);
      expect(app.texts()).toContain(zh.title.off);
      return;
    }
    await app.clock!.runFor(1000);
    expect(app.texts()).toContain(zh.title.on);
  });
}
