import { cleanup, computed, effect, host, keymap, Notifications, setColorScheme, untracked, View } from "nsh";
import { Application, currentWindow, Menu, Tray, type MenuItem } from "nsh/desktop";
import { markPath } from "../../ui/Controls";
import { os, setSwitchWords } from "../../ui/Desktop";
import type { Skin } from "../../ui/skin";
import { Home } from "../Home";
import { listenForDesktopLaunches } from "../desktopLaunch";
import { readLink } from "../links";
import { business } from "../live";
import { chooseLanguage } from "../strings/feedback";
import { zh } from "../zh";
import { ActivityTab } from "./activity";
import { Gallery } from "./Gallery";
import { entries, type DesktopApp, type Entry } from "./app";
import type { DesktopBusiness } from "./business";
import { RulesTab } from "./rules";
import { SettingsTab } from "./settings";
import { shell } from "./strings";
import { desktopName } from "../../ui/look";
import { openTrayFlyout } from "./TrayFlyout";
import { SubscriptionsTab } from "./subscriptions";

export function Content(props: { app: DesktopApp; skin: Skin }) {
  const tab = () => props.app.home.tab();
  if (host.params.gallery) return <Gallery />;
  return <View class="flex-1 min-w-0" style={{ pointerEvents: "box-none" }}>
    <If when={tab() === 0}><Home home={props.app.home} skin={props.skin} app={props.app} /></If>
    <If when={tab() === 1}><RulesTab app={props.app} /></If>
    <If when={tab() === 2}><ActivityTab app={props.app} /></If>
    <If when={tab() === 4}><SubscriptionsTab app={props.app} /></If>
    <If when={tab() === 5}><SettingsTab app={props.app} /></If>
  </View>;
}

const svg = (body: string) => `data:image/svg+xml;utf8,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">${body}</svg>`)}`;
function trayIcon(phase: string, waiting: boolean) {
  const ink = os === "macos" ? "black" : phase === "on" && !waiting ? "#365FF5" : "#8E8E93";
  const faint = phase !== "on" || waiting;
  const dot = waiting ? "#8E8E93" : phase === "failed" ? "#E7000B" : phase === "connecting" || phase === "disconnecting" ? "#00A6F4" : "";
  return svg(`<path d="${markPath}" fill="${ink}" opacity="${faint && !dot ? 0.5 : 1}"/>${dot ? `<circle cx="84" cy="84" r="14" fill="${os === "macos" ? "black" : dot}"/>` : ""}`);
}

export function useSystem(app: DesktopApp) {
  let pending: Promise<"quit" | "cancelled"> | undefined;
  const prepareQuit = () => pending ??= business()?.App.quit("user").catch(() => "quit" as const) ?? Promise.resolve("quit" as const);
  async function quit() {
    if (pending) return;
    if (await prepareQuit() === "quit") Application.quit();
    else {
      pending = undefined;
      Application.cancelQuitRequest();
    }
  }
  cleanup(Application.on("quitRequest", quit));
  Application.setQuitRequestOptions({ system: true });
  cleanup(() => Application.setQuitRequestOptions({ system: false }));
  cleanup(Application.on("quit", async () => { await prepareQuit(); }));
  const home = app.home;
  const window = currentWindow();
  const show = () => { window.show(); window.focus(); };
  const busy = () => home.phase() === "connecting" || home.phase() === "disconnecting";
  const toggleLabel = computed(() => home.phase() === "on" ? shell.disconnect : home.phase() === "connecting" ? shell.cancel : home.phase() === "failed" ? shell.retry : shell.connect);
  const detail = computed(() => home.mode() === "smart" ? shell.byRules : home.mode() === "direct" ? shell.direct : `${home.node().region.name} · ${home.node().name}`);
  const status = computed(() => home.phase() === "on" && home.mode() === "direct" ? zh.modes.direct : zh.title[home.phase()]);
  const modes = (): MenuItem[] => (Object.keys(zh.modes) as (keyof typeof zh.modes)[]).map(mode => ({
    label: zh.modes[mode], checked: home.mode() === mode, onSelect: () => home.mode.set(mode),
  }));
  const pages = (withShortcuts: boolean): MenuItem[] => entries.map((entry, index) => ({
    label: zh.tabs[entry], shortcut: withShortcuts ? `mod+${index + 1}` : undefined, checked: home.tab() === entry, onSelect: () => { app.home.tab.set(entry); show(); },
  }));

  if (os === "macos") effect(() => Menu.setApplicationMenu([
    { label: desktopName, submenu: [
      { label: shell.about, onSelect: () => { app.go(5, "about"); show(); } },
      { type: "separator" },
      { label: shell.settings, shortcut: "mod+,", onSelect: () => { app.go(5); show(); } },
      { type: "separator" },
      { role: "hide" }, { role: "hideOthers" }, { role: "showAll" },
      { type: "separator" },
      { label: shell.quit, shortcut: "mod+q", onSelect: () => void quit() },
    ] },
    { label: shell.edit, submenu: [{ role: "undo" }, { role: "redo" }, { type: "separator" }, { role: "cut" }, { role: "copy" }, { role: "paste" }, { role: "selectAll" }] },
    { label: shell.connection, submenu: [
      { label: toggleLabel(), shortcut: "mod+k", disabled: home.phase() === "disconnecting", onSelect: home.activate },
      { type: "separator" },
      ...modes(),
    ] },
    { label: shell.view, submenu: [...pages(true), { type: "separator" }, { label: shell.back, shortcut: "mod+[", disabled: !app.canGoBack(), onSelect: app.back }] },
    { label: shell.window, submenu: [{ role: "minimize" }, { role: "zoom" }, { type: "separator" }, { label: shell.showWindow, onSelect: show }, { role: "close" }] },
    { label: shell.help, submenu: [{ label: shell.releaseNotes, onSelect: () => { app.go(5, "notes"); show(); } }] },
  ]));
  if (os !== "macos") {
    const bindings: Record<string, () => void> = { "mod+k": () => { if (home.phase() !== "disconnecting") home.activate(); }, "mod+,": () => app.go(5), "alt+left": app.back };
    entries.forEach((entry, index) => { bindings[`mod+${index + 1}`] = () => app.home.tab.set(entry); });
    for (const [keystroke, handler] of Object.entries(bindings)) keymap.bind(keystroke, handler, { when: keystroke === "alt+left" ? "notEditing" : "always" });
  }

  setSwitchWords(() => shell.switchWords);
  effect(() => Tray.set(!app.settings.prefs().tray ? null : {
    icon: trayIcon(home.phase(), app.authorizing() || app.offline()),
    tooltip: shell.trayTitle(status(), home.phase() === "on" || home.phase() === "connecting" ? detail() : zh.unprotected),
    menu: [
      { label: shell.trayTitle(status(), home.phase() === "on" || home.phase() === "connecting" ? detail() : zh.unprotected), disabled: true },
      { label: toggleLabel(), disabled: home.phase() === "disconnecting", onSelect: home.activate },
      { type: "separator" },
      ...modes(),
      { type: "separator" },
      { label: shell.showWindow, onSelect: show },
      { label: shell.quit, shortcut: os === "macos" ? "mod+q" : undefined, onSelect: () => void quit() },
    ],
    onClick: os === "macos" ? undefined : os === "windows" ? ({ bounds }) => openTrayFlyout(app, bounds, show) : show,
  }));
  cleanup(() => Tray.set(null));
  const pageOf = { 0: "home", 1: "home", 2: "activity", 4: "profiles", 5: "settings" } as const;
  effect(() => business()?.App.setPage(pageOf[home.tab() as Entry] ?? "home"));
  effect(() => (business() as DesktopBusiness | null)?.Desktop?.setTrayAvailable(app.settings.prefs().tray));

  const background = () => app.settings.prefs().background;
  effect(() => {
    Application.setQuitMode(background() ? "explicit" : "platform");
    window.set({ closeOnPress: !background() });
  });
  cleanup(window.on("closePress", () => { if (background()) window.hide(); }));

  effect(() => setColorScheme(app.settings.prefs().appearance));
  effect(() => chooseLanguage(app.settings.prefs().language));

  let last = untracked(home.phase);
  effect(() => {
    const now = home.phase();
    if (now === last) return;
    last = now;
    if (now !== "failed" || !app.settings.prefs().notifications || window.state()?.focused) return;
    void Notifications.requestPermission().then(permission => {
      if (permission !== "granted") return;
      void Notifications.show({ id: "connection", title: zh.title.failed, body: `${zh.unreachable(home.node().name)} · ${zh.noReply}` });
    });
  });
  cleanup(Notifications.on("press", show));

  function follow(text: string) {
    const link = readLink(text);
    if (!link) return;
    if (link.kind === "install") { app.pending.set({ kind: "import", url: link.url, name: link.name }); app.go(4); show(); }
    else if (link.kind === "provider") { app.pending.set({ kind: "provider", url: link.url }); app.go(4); show(); }
    else {
      const on = home.phase() === "on" || home.phase() === "connecting";
      if (link.kind === "toggle" || (link.kind === "connect") !== on) home.activate();
    }
  }
  listenForDesktopLaunches(follow, paths => {
    const backup = paths.find(path => /\.owbak$/i.test(path));
    const configuration = paths.find(path => /\.ya?ml$/i.test(path));
    if (backup) { app.pending.set({ kind: "restore", path: backup }); app.go(5); }
    else if (configuration) { app.pending.set({ kind: "file", path: configuration }); app.go(4); }
  });
  return { show, busy };
}

export type { Entry };
