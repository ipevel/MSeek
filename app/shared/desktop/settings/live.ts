import { openUrl, signal } from "nsh";
import { checkForUpdate, downloadUpdate, installAndRestart, shellInfo, type AppUpdate } from "nsh/updater";
import { os } from "../../../ui/Desktop";
import type * as Api from "../../api/types";
import { defaults, type Preferences } from "../../fixtures/settings";
import { BusinessError, call, keepInSettings } from "../../live";
import type { SettingsAdapter } from "../../state/settings";
import type { DesktopBusiness } from "../business";

const unsupported = () => new BusinessError("unsupported_method");

const versions = signal<Api.Versions | null>(null);
export const liveKernel = () => versions()?.core;

type DesktopPreferences = Pick<Preferences, "tray" | "auto" | "frequency" | "refresh">;
const keys = ["tray", "auto", "frequency", "refresh"] as const;
const desktopDefaults: DesktopPreferences = { tray: os !== "linux", auto: defaults.auto, frequency: defaults.frequency, refresh: defaults.refresh };
function restored(stored: Record<string, unknown>): DesktopPreferences {
  return {
    tray: typeof stored.tray === "boolean" ? stored.tray : desktopDefaults.tray,
    auto: typeof stored.auto === "boolean" ? stored.auto : desktopDefaults.auto,
    frequency: stored.frequency === "weekly" || stored.frequency === "daily" ? stored.frequency : desktopDefaults.frequency,
    refresh: stored.refresh === "six" || stored.refresh === "daily" ? stored.refresh : desktopDefaults.refresh,
  };
}
const kept = signal<DesktopPreferences>({ ...desktopDefaults });
keepInSettings("desktopSettings", () => kept(), stored => kept.set(restored(stored)));

export const desktopSettings: SettingsAdapter = (base, api) => {
  const reports = signal<Api.CrashReport[]>([]);
  const readReports = () => api.About.crashReports().then(list => reports.set(list), () => reports.set([]));
  const desktop = (api as Partial<DesktopBusiness>).Desktop;
  const running = signal(false);
  let update: AppUpdate | null = null;
  const snapshot = () => {
    const shown = base.snapshot();
    return { ...shown, local: { ...shown.local, settings: { ...shown.local.settings, ...kept() } },
      running: running(), reports: reports().length > 0, version: versions()?.app ?? shown.version };
  };
  const readVersions = () => (api as Partial<DesktopBusiness>).Desktop?.versions().then(read => versions.set(read), () => undefined);
  return {
    ...base,
    snapshot,
    async loadSettings() {
      await base.loadSettings();
      await Promise.all([readReports(), readVersions(), desktop?.service?.("status").then(value => running.set(value), () => running.set(false))]);
      return snapshot();
    },
    saveSettings(patch) {
      const own = Object.fromEntries(Object.entries(patch).filter(([key]) => (keys as readonly string[]).includes(key))) as Partial<DesktopPreferences>;
      const rest = Object.fromEntries(Object.entries(patch).filter(([key]) => !(keys as readonly string[]).includes(key))) as Partial<Preferences>;
      if (Object.keys(own).length) kept.update(current => ({ ...current, ...own }));
      if (Object.keys(rest).length) base.saveSettings(rest);
      return snapshot();
    },
    async controlService(action) {
      if (!desktop?.service) throw unsupported();
      running.set(await call(() => desktop.service(action)));
    },
    async checkUpdate() {
      update = null;
      if (!shellInfo().version) throw unsupported();
      update = await call(() => checkForUpdate());
      return update !== null;
    },
    async installUpdate() {
      if (!update) throw unsupported();
      if (os !== "macos" || !update.canInstall) {
        if (!(await openUrl(update.url)).opened) throw new BusinessError("browser_failed");
        return;
      }
      await call(() => downloadUpdate());
      await call(() => installAndRestart());
    },
    async clearReports() {
      if (!desktop?.clearReports) throw unsupported();
      try { await call(() => desktop.clearReports()); }
      finally { await readReports(); }
    },
  };
};
