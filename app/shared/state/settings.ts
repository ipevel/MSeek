import { cleanup, effect, Picker, setColorScheme, signal, untracked } from "nsh";
import { mkdir, unlink, writeFile } from "fs/promises";
import { homedir } from "os";
import { confirmAction, createFeedback } from "../../ui/Feedback";
import type { Platform } from "../../ui/skin";
import type * as Api from "../api/types";
import { defaults, settingsFixtures, type Backup, type Preferences, type SettingsScenario } from "../fixtures/settings";
import { business, BusinessError, call } from "../live";
import { profileView } from "./subscriptions";

function preferencesOf(view: Api.SettingsView | undefined): Preferences {
  if (!view) return { ...defaults };
  return { ...defaults, appearance: view.appearance, language: view.language, notifications: view.notifications, login: view.launchAtLogin,
    background: view.closeAction === "hide",
    tun: view.tun, proxy: view.systemProxy, networks: view.includeAllNetworks, lan: view.allowLan, port: view.mixedPort, latency: view.delayTest,
    stack: view.tunStack === "system" || view.tunStack === "mixed" ? view.tunStack : "config",
    routing: view.perAppMode === "include" ? "only" : view.perAppMode === "exclude" ? "exclude" : "all", apps: view.perAppPackages };
}
function patchOf(patch: Partial<Preferences>): Api.SettingsPatch {
  const { appearance, language, notifications, login, background, tun, proxy, networks, lan, port, latency, stack, routing, apps } = patch;
  return { appearance, language, notifications, launchAtLogin: login, closeAction: background === undefined ? undefined : background ? "hide" : "quit",
    tun, systemProxy: proxy, includeAllNetworks: networks, allowLan: lan,
    mixedPort: port, delayTest: latency, tunStack: stack === undefined ? undefined : stack === "config" ? "profile" : stack,
    perAppMode: routing === undefined ? undefined : routing === "only" ? "include" : routing === "exclude" ? "exclude" : "off", perAppPackages: apps };
}
async function pickToPath() {
  const [picked] = await Picker.pickFiles({ maxSize: 33554432 });
  if (!picked?.file) return null;
  const folder = `${homedir()}/tmp/restore`;
  await mkdir(folder, { recursive: true });
  const path = `${folder}/${picked.name.replace(/[\\/]/g, "_")}`;
  await writeFile(path, new Uint8Array(await picked.file.arrayBuffer()));
  return { path, name: picked.name };
}

export function businessSettings(api: Api.MSeek, failed: (error: unknown) => void, drive = false) {
  const view = signal<{ read: Api.Accessor<Api.SettingsView> } | null>(null);
  const targets = signal<{ read: Api.Accessor<Api.BackupView> } | null>(null);
  const overlay = signal<Partial<Preferences>>({});
  const opened = Promise.all([
    api.Settings.settings().then(read => view.set({ read })),
    api.Backup.view().then(read => targets.set({ read })),
  ]);
  const cloud = () => targets()?.read().targets.find(target => target.provider === (drive ? "google_drive" : "icloud"));
  const targetId = () => {
    const target = cloud();
    if (!target) throw new BusinessError("cloud_unavailable");
    return target.id;
  };
  const entries = signal<Api.BackupEntry[]>([]);
  const listCloud = async () => {
    const id = cloud()?.id;
    entries.set(id ? await call(() => api.Backup.list(id)) : []);
  };
  let file: { path: string; backup: Backup; copied: boolean } | null = null;
  const backupOf = (name: string, info: Api.FileInfo, settings: Preferences): Backup =>
    ({ name, records: Array.from({ length: info.profiles }, (_, index) => String(index)), settings, modified: info.createdAt * 1000 });
  const versions = api.About.versions();
  const licences = api.About.licenses().map(item => `${item.name} · ${item.license}`);
  const snapshot = () => {
    const settings = { ...preferencesOf(view()?.read()), ...overlay() };
    return {
      local: { name: "MSeek", records: profileView().rows.map(row => row.name), settings, modified: Date.now() },
      cloud: entries().map(entry => backupOf(entry.id, entry.info, settings)),
      signedIn: !!cloud(), running: true, reports: false, version: versions.app, applications: [], licences,
      lastBackupAt: cloud()?.lastBackupAt ?? null, lastBackupError: cloud()?.lastError ?? null,
    };
  };
  const documents = async (name: string) => {
    const folder = `${homedir()}/Documents`;
    await mkdir(folder, { recursive: true });
    return `${folder}/${name}`;
  };
  const stamp = () => new Date().toISOString().slice(0, 10);
  return {
    snapshot,
    async loadSettings() {
      await opened;
      await listCloud().catch(failed);
      return snapshot();
    },
    saveSettings(patch: Partial<Preferences>) {
      overlay.update(current => ({ ...current, ...patch }));
      void call(() => api.Settings.update(patchOf(patch))).catch(failed)
        .finally(() => overlay.update(current => Object.fromEntries(Object.entries(current).filter(([key]) => !(key in patch)))));
      return snapshot();
    },
    async selectBackup(_legacy: boolean, opened?: string) {
      const picked = opened ? { path: opened, name: opened.split(/[\\/]/).pop() ?? opened } : await pickToPath();
      if (!picked) throw new BusinessError("cancelled");
      const info = await call(() => api.Backup.inspectFile(picked.path));
      const backup = backupOf(picked.name, info, snapshot().local.settings);
      file = { path: picked.path, backup, copied: !opened };
      return backup;
    },
    async restoreBackup(backup: Backup, replace: boolean) {
      const mode = replace ? "replace" : "merge";
      if (file && backup === file.backup) {
        try { await call(() => api.Backup.restoreFile(file!.path, mode)); }
        finally { if (file?.copied) await unlink(file.path).catch(() => undefined); file = null; }
      } else await call(() => api.Backup.restore(targetId(), backup.name, mode));
      return snapshot();
    },
    async createBackup(destination: "cloud" | "file") {
      if (destination === "cloud") {
        await call(() => api.Backup.backupNow());
        await listCloud();
      } else await call(async () => api.Backup.exportFile(await documents(`mseek-${stamp()}.owbak`)));
      return snapshot().local;
    },
    async setCloudSession(active: boolean) {
      if (drive) await call(() => active ? api.Backup.signInGoogle() : api.Backup.signOutGoogle());
      else await call(() => active ? api.Backup.enableICloud() : api.Backup.disableTarget(targetId()));
      targets.set({ read: await api.Backup.view() });
      await listCloud();
      if (!active) entries.set([]);
    },
    async deleteCloudBackups() {
      await call(() => api.Backup.deleteAll(targetId()));
      entries.set([]);
    },
    async controlService(_action: "restart" | "enable" | "disable" | "uninstall") {},
    async checkUpdate() { return false; },
    async installUpdate() {},
    async clearReports() {},
    async exportReport(kind: "diagnostics" | "crashes") {
      const path = await documents(`mseek-${kind}-${stamp()}.zip`);
      await call(() => api.About.exportDiagnostics(path));
      return path;
    },
    async openSystem(target: "software" | "systemSettings") { return target; },
  };
}
import { chooseLanguage, common, language, translate } from "../strings/feedback";
import { settings } from "../strings/settings";

export type SettingsSource = ReturnType<typeof businessSettings>;
export type SettingsAdapter = (base: SettingsSource, api: Api.MSeek, failed: (error: unknown) => void) => SettingsSource;

export function createSettings(platform: Platform, scenario: SettingsScenario = "ready", adapt?: SettingsAdapter) {
  const layer = business();
  const failed = (error: unknown) => feedback.show({ message: error instanceof BusinessError ? error.message : shared("failed"), error: true });
  const live = layer ? businessSettings(layer, failed, platform === "windows" || platform === "linux") : null;
  const api = layer && live ? adapt ? adapt(live, layer, failed) : live : settingsFixtures(platform, scenario);
  const snapshot = signal(api.snapshot());
  if (layer) {
    effect(() => snapshot.set(api.snapshot()));
    effect(() => {
      const { language: chosen, appearance } = snapshot().local.settings;
      if (untracked(language) !== chosen) chooseLanguage(chosen);
      setColorScheme(appearance);
    });
  }
  const prefs = () => snapshot().local.settings;
  const text = (key: keyof typeof settings) => translate(prefs().language, settings[key]);
  const shared = (key: keyof typeof common) => translate(prefs().language, common[key]);
  const phase = signal<"loading" | "ready" | "error">("loading");
  const feedback = createFeedback();
  const busy = signal(false);
  const port = signal(String(prefs().port));
  const invalid = signal(false);
  const available = signal(false);
  const backups = signal<Backup[]>([]);
  const chosen = signal(0);
  const mode = signal<"merge" | "replace">("merge");
  let disposed = false;
  cleanup(() => { disposed = true; });
  const wait = () => new Promise<void>(resolve => setTimeout(resolve, 300));
  async function load() {
    phase.set("loading");
    await wait();
    if (disposed) return;
    try {
      snapshot.set(await api.loadSettings());
      phase.set("ready");
    } catch { phase.set("error"); }
  }
  void load();
  function save(patch: Partial<Preferences>) {
    snapshot.set(api.saveSettings(patch));
    if (patch.appearance) setColorScheme(patch.appearance);
  }
  function savePort() {
    const value = Number(port());
    invalid.set(!/^\d+$/.test(port()) || value < 1 || value > 65535);
    if (!invalid()) save({ port: value });
  }
  async function run(operation: () => Promise<unknown>, message = text("simulated")) {
    if (busy()) return;
    busy.set(true);
    feedback.show({ busy: true, message: shared("working") });
    try {
      await wait();
      if (disposed) return;
      await operation();
      snapshot.set(api.snapshot());
      if (message) feedback.show({ message });
      else feedback.dismiss();
    } catch (error) {
      if (error instanceof BusinessError && error.cause === "cancelled") feedback.dismiss();
      else failed(error);
    }
    finally { busy.set(false); }
  }
  async function ask(key: keyof typeof settings, impact: keyof typeof settings, operation: () => Promise<unknown>, message?: string) {
    if (!busy() && await confirmAction(prefs().language, text(key) + text("ask"), text(impact), text(key))) await run(operation, message);
  }
  async function select(source: "fromFile" | "legacy" | "cloud", path?: string) {
    if (busy()) return;
    mode.set("merge");
    chosen.set(0);
    if (source === "cloud") backups.set(snapshot().cloud);
    else await run(async () => { backups.set([await api.selectBackup(source === "legacy", path)]); }, "");
  }
  function restore() {
    const backup = backups()[chosen()];
    const replace = mode() === "replace";
    const apply = async () => {
      const result = await api.restoreBackup(backup, replace);
      port.set(String(result.local.settings.port));
      invalid.set(false);
      setColorScheme(result.local.settings.appearance);
    };
    backups.set([]);
    if (replace) return ask("replace", "replaceHint", apply, text("restored"));
    return run(apply, text("restored"));
  }
  return { phase, load, text, shared, feedback, busy, snapshot, prefs, save, port, invalid, savePort,
    backups, chosen, mode, select, restore, available,
    backup: (destination: "file" | "cloud") => run(() => api.createBackup(destination), text("success")),
    session: (active: boolean) => active ? run(() => api.setCloudSession(true)) : ask("signOut", "signedOutHint", () => api.setCloudSession(false)),
    remove: () => ask("remove", "irreversible", api.deleteCloudBackups),
    service: (key: "enable" | "restart" | "disable" | "uninstall") => key === "enable" ? run(() => api.controlService(key)) : ask(key, "interrupt", () => api.controlService(key)),
    update: () => run(async () => available.set(await api.checkUpdate()), ""),
    install: () => ask("install", "interrupt", async () => { await api.installUpdate(); available.set(false); }),
    clearReports: () => ask("clearCrash", "irreversible", api.clearReports),
    report: async (kind: "diagnostics" | "crashes") => {
      const label = text(kind === "diagnostics" ? "exportDiagnostics" : "exportCrashes");
      if (!busy() && await confirmAction(prefs().language, label + text("ask"), text("privacy"), label, false)) {
        await run(() => api.exportReport(kind), shared("exported"));
      }
    },
    system: (target: "software" | "systemSettings") => run(() => api.openSystem(target)),
  };
}
