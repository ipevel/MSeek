import { effect, host, platform, signal, untracked } from "nsh";
import type * as Api from "../api/types";
import { business, preferences } from "../live";

export type PerAppMode = "all" | "only" | "except";

export interface InstalledApp {
  id: string;
  name: string;
  system?: boolean;
}

const samples: InstalledApp[] = [
  { id: "com.android.chrome", name: "Chrome" },
  { id: "com.google.android.youtube", name: "YouTube" },
  { id: "org.telegram.messenger", name: "Telegram" },
  { id: "com.google.android.apps.maps", name: "Google Maps" },
  { id: "com.tencent.mm", name: "WeChat" },
  { id: "com.eg.android.AlipayGphone", name: "Alipay" },
  { id: "com.netease.cloudmusic", name: "NetEase Cloud Music" },
  { id: "com.android.camera", name: "Camera", system: true },
  { id: "com.android.settings", name: "Settings", system: true },
];

const toMode = { off: "all", include: "only", exclude: "except" } as const satisfies Record<Api.PerAppMode, PerAppMode>;
const fromMode = { all: "off", only: "include", except: "exclude" } as const satisfies Record<PerAppMode, Api.PerAppMode>;

export function createPerApp() {
  const mode = signal<PerAppMode>("all");
  const picked = signal<string[]>([]);
  effect(() => {
    const stored = business() ? preferences() : null;
    if (stored) untracked(() => { mode.set(toMode[stored.perAppMode]); picked.set(stored.perAppPackages); });
  });
  const save = (patch: Api.SettingsPatch) => {
    void business()?.Settings.update(patch).catch(error => console.error(`per-app: ${String(error)}`));
  };
  const system = signal(false);
  const apps = signal<InstalledApp[]>(host.available() ? [] : samples);
  let needsLoad = platform.os === "android" && host.available();
  const post = (nextMode: PerAppMode, apps: string[]) => {
    if (platform.os === "android" && host.available()) host.post("per-app", { mode: nextMode, apps });
  };
  return {
    mode: () => mode(),
    picked: () => picked(),
    system: () => system(),
    apps() {
      if (needsLoad) {
        needsLoad = false;
        host.call<InstalledApp[]>("installed-apps").then(list => apps.set(list)).catch(() => { needsLoad = true; });
      }
      return apps().filter(app => system() || !app.system).sort((a, b) => a.name.localeCompare(b.name));
    },
    setMode(next: PerAppMode) { mode.set(next); save({ perAppMode: fromMode[next] }); post(next, picked()); },
    toggle(id: string) {
      const list = picked().includes(id) ? picked().filter(item => item !== id) : [...picked(), id];
      picked.set(list);
      save({ perAppPackages: list });
      post(mode(), list);
    },
    showSystem: (on: boolean) => system.set(on),
    reset() { mode.set("all"); picked.set([]); system.set(false); save({ perAppMode: "off", perAppPackages: [] }); post("all", []); },
  };
}

export const perAppStore = createPerApp();
